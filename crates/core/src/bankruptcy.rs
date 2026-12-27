//! Зарплата, увольнение, закрытие фирмы и её долги (раздел 7 описания).

use crate::firms::{Closure, ClosureReason, Debt, DepartureReason, Estate};
use crate::goods::{Qty, UNIT};
use crate::{AccountId, Good, Money, SimError, World};

impl World {
    /// День зарплаты. Нечем платить – владелец может добавить своих, если работники всё ещё окупаются. Иначе
    /// все получают поровну от долга, сколько есть, и фирма разоряется.
    pub(crate) fn pay_wages(&mut self, owner: usize) -> Result<(), SimError> {
        let missing = self.wages_due(owner) - self.firm_money(owner);
        if missing > 0 {
            let contribution: f64 =
                self.staff(owner).iter().map(|&worker| self.contribution(worker as usize)).sum();
            if contribution > self.payroll(owner) && missing as f64 <= self.largest_stake(owner) {
                self.invest(owner, missing)?;
            }
        }
        let mut debts = std::mem::take(&mut self.firm(owner).debts);
        for worker in self.staff(owner).to_vec() {
            let amount = std::mem::take(&mut self.bots.wage_due[worker as usize]);
            debts.push(Debt { worker, amount });
        }
        self.pay_debts(self.bots.firm_account[owner], &mut debts)?;
        if debts.is_empty() {
            return Ok(());
        }
        self.firm(owner).debts = debts;
        self.close_firm(owner, ClosureReason::Bankrupt)
    }

    /// Делит деньги счёта между теми, кому должны. Погашенные долги пропадают из списка.
    /// Денег хватает – каждый получает всё, не хватает – одну и ту же долю своего.
    fn pay_debts(&mut self, from: AccountId, debts: &mut Vec<Debt>) -> Result<(), SimError> {
        let total: i128 = debts.iter().map(|debt| i128::from(debt.amount)).sum();
        let money = i128::from(self.ledger.balance(from)?);
        for debt in debts.iter_mut() {
            let due = i128::from(debt.amount);
            let paid = if money >= total { due } else { due * money / total } as Money;
            self.ledger.transfer(from, self.bots.accounts[debt.worker as usize], paid)?;
            debt.amount -= paid;
        }
        debts.retain(|debt| debt.amount > 0);
        Ok(())
    }

    /// Работник уходит: ему платят за отработанное, а место возвращается фирме. Чего на счёте не хватило,
    /// заплатят в ближайший день зарплаты.
    pub(crate) fn leave_firm(&mut self, worker: usize) -> Result<(), SimError> {
        let Some(owner) = self.employer(worker) else {
            return Ok(());
        };
        let amount = std::mem::take(&mut self.bots.wage_due[worker]);
        let paid = amount.min(self.firm_money(owner));
        self.ledger.transfer(self.bots.firm_account[owner], self.bots.accounts[worker], paid)?;
        self.goods.return_place(worker, owner);
        self.bots.machine_goal[worker] = false;
        self.bots.promised_machines[worker] = 0;
        self.bots.employer[worker] = None;
        let firm = self.firm(owner);
        firm.workers.retain(|&other| other as usize != worker);
        if paid < amount {
            firm.debts.push(Debt { worker: worker as u32, amount: amount - paid });
        }
        Ok(())
    }

    /// Уволенный остаётся без дела и сначала ищет место не хуже прежнего.
    pub(crate) fn dismiss(&mut self, worker: usize) -> Result<(), SimError> {
        let wage = self.daily_wage(worker);
        self.leave_firm(worker)?;
        self.start_anew(worker, self.bots.profession[worker]);
        self.bots.jobless[worker] = true;
        self.bots.jobless_days[worker] = 0;
        self.bots.wished_wage[worker] = wage;
        Ok(())
    }

    /// Фирмы больше нет. Инструменты мест идут на продажу, остаток счёта – владельцу. Если фирма осталась должна,
    /// всё это и товар на полке принадлежит работникам, пока долг не погашен.
    pub(crate) fn close_firm(&mut self, owner: usize, reason: ClosureReason) -> Result<(), SimError> {
        for worker in self.staff(owner).to_vec() {
            self.note_departure(worker as usize, DepartureReason::Closed);
            self.dismiss(worker as usize)?;
        }
        let good = self.bots.profession[owner];
        let stock = self.goods.shop(good, owner);
        let tools = self.sell_places(owner)?;
        let firm = self.bots.firm[owner].take().expect("закрывают открытую фирму");
        let (account, mut debts) = (self.bots.firm_account[owner], firm.debts);
        self.pay_debts(account, &mut debts)?;
        self.closures.push(Closure {
            owner,
            good,
            days: self.day - firm.opened_on,
            most_workers: firm.most_workers,
            reason: if debts.is_empty() { reason } else { ClosureReason::Bankrupt },
            debt: debts.iter().map(|debt| debt.amount).sum(),
        });
        if debts.is_empty() {
            return self.take_rest(owner);
        }
        let mut goods = [0; Good::COUNT];
        goods[good as usize] = stock;
        goods[Good::Tools as usize] += tools;
        self.bots.estate[owner] = Some(Estate { since: self.day, goods, debts });
        self.bots.no_firm_until[owner] = self.day + self.config.firms.ban_days;
        Ok(())
    }

    fn take_rest(&mut self, owner: usize) -> Result<(), SimError> {
        let rest = self.firm_money(owner);
        Ok(self.ledger.transfer(self.bots.firm_account[owner], self.bots.accounts[owner], rest)?)
    }

    /// Выставляет на продажу все места фирмы. Машины разбирают, как при смене профессии. Возвращает, сколько
    /// инструментов попало на полку. Обломок меньше целого инструмента никто не купит, владелец берёт его себе.
    fn sell_places(&mut self, owner: usize) -> Result<Qty, SimError> {
        let mut tools = 0;
        while let Some(place) = self.goods.depot(owner).last() {
            let returned = self.salvaged(place.installed);
            tools += self.goods.sell_place(owner, returned)?;
        }
        if tools == 0 || self.bots.profession[owner] == Good::Tools {
            return Ok(tools);
        }
        // Полка могла быть занята остатками прежней профессии: тогда цена у них общая.
        self.bots.price[Good::Tools as usize][owner] = self.local_price(Good::Tools, owner);
        let scrap = tools % UNIT;
        self.goods.hand_over(Good::Tools, owner, owner, scrap)?;
        Ok(tools - scrap)
    }

    /// Свой товар на полке, без того, что принадлежит разорившейся фирме.
    pub(crate) fn own_shelf(&self, good: Good, bot: usize) -> Qty {
        self.goods.shop(good, bot) - self.estate_left(good, bot)
    }

    pub(crate) fn estate_left(&self, good: Good, bot: usize) -> Qty {
        self.bots.estate[bot].as_ref().map_or(0, |estate| estate.goods[good as usize])
    }

    /// Вечер: выручка от имущества разорившихся идёт работникам. Долг погашен – остальное снова у владельца.
    /// Прошёл срок – неоплаченное списывают.
    pub(crate) fn settle_estates(&mut self) -> Result<(), SimError> {
        for owner in 0..self.bots.len() {
            let Some(mut estate) = self.bots.estate[owner].take() else {
                continue;
            };
            self.pay_debts(self.bots.firm_account[owner], &mut estate.debts)?;
            // Залежавшееся могли выбросить.
            for good in Good::ALL {
                let left = &mut estate.goods[good as usize];
                *left = (*left).min(self.goods.shop(good, owner));
            }
            let is_late = self.day - estate.since >= self.config.firms.debt_days;
            if is_late {
                let unpaid: i128 = estate.debts.iter().map(|debt| i128::from(debt.amount)).sum();
                self.month.written_off += unpaid;
            }
            if estate.debts.is_empty() || is_late {
                self.take_rest(owner)?;
            } else {
                self.bots.estate[owner] = Some(estate);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hiring::tests::{FIRST, OWNER, check, open, workshop};
    use crate::{DAYS_PER_MONTH, Place};

    const SECOND: usize = 2;

    /// Фирма с двумя работниками, у каждого место с машиной.
    fn staffed(money: Money) -> World {
        let mut world = workshop(10);
        open(&mut world, 100.0, money);
        for bot in [FIRST, SECOND] {
            world.hire(bot, OWNER).unwrap();
            world.goods.forage(Good::Tools, bot, 15 * UNIT).unwrap();
            world.goods.install(bot, 10 * UNIT).unwrap();
        }
        world
    }

    fn tools(world: &World) -> Qty {
        let flows = world.goods.flows(Good::Tools);
        flows.worn + flows.lost
    }

    #[test]
    fn wages_are_paid_from_the_firm_account() {
        let mut world = staffed(1000);
        (world.bots.wage_due[FIRST], world.bots.wage_due[SECOND]) = (500, 300);
        let before = [FIRST, SECOND, OWNER].map(|bot| world.money(bot));
        world.pay_wages(OWNER).unwrap();
        let after = [FIRST, SECOND, OWNER].map(|bot| world.money(bot));
        assert_eq!(after, [before[0] + 500, before[1] + 300, before[2]]);
        assert_eq!(world.firm_money(OWNER), 200);
        assert_eq!(world.wages_due(OWNER), 0);
        check(&world);
    }

    /// Пока работники окупаются, владелец добавляет своих денег, но не больше доли, которой готов рискнуть.
    #[test]
    fn owner_saves_a_profitable_firm() {
        let mut world = staffed(1000);
        world.bots.wage_due[FIRST] = 5000;
        let own = world.money(OWNER);
        world.pay_wages(OWNER).unwrap();
        assert!(world.has_firm(OWNER));
        assert_eq!((world.money(OWNER), world.firm_money(OWNER)), (own - 4000, 0));

        world.bots.wage_due[FIRST] = 5000;
        world.bots.risk[OWNER] = 0.01;
        world.pay_wages(OWNER).unwrap();
        assert!(!world.has_firm(OWNER), "столько он не вложит");
        assert_eq!(world.money(OWNER), own - 4000, "личные деньги долгов не покрывают");
        check(&world);
    }

    /// Денег меньше, чем долгов: каждый получает одну и ту же долю, остальное – долг фирмы.
    #[test]
    fn bankrupt_firm_pays_what_it_has_and_owes_the_rest() {
        let mut world = staffed(900);
        world.bots.price[Good::Clothes as usize][OWNER] = 1.0;
        world.goods.produce(Good::Clothes, OWNER, 3 * UNIT).unwrap();
        (world.bots.wage_due[FIRST], world.bots.wage_due[SECOND]) = (2000, 1000);
        let before = [FIRST, SECOND].map(|bot| world.money(bot));
        let (scrap, own) = (tools(&world), world.goods.own(Good::Tools, OWNER));
        world.pay_wages(OWNER).unwrap();
        assert_eq!([FIRST, SECOND].map(|bot| world.money(bot)), [before[0] + 600, before[1] + 300]);
        assert!(world.is_jobless(FIRST) && world.is_jobless(SECOND));
        let closure = world.closures()[0];
        assert_eq!((closure.reason, closure.debt, closure.most_workers), (ClosureReason::Bankrupt, 2100, 2));
        // С каждого места пять рабочих инструментов и половина машины.
        assert_eq!(world.goods.shop(Good::Tools, OWNER), 20 * UNIT);
        assert_eq!(tools(&world) - scrap, 10 * UNIT);
        assert_eq!(world.goods.own(Good::Tools, OWNER), own, "своё место у владельца осталось");
        assert_eq!(world.estate_left(Good::Tools, OWNER), 20 * UNIT);
        assert_eq!(world.estate_left(Good::Clothes, OWNER), 3 * UNIT);
        assert_eq!(world.own_shelf(Good::Clothes, OWNER), 0);
        assert_eq!(world.bots.no_firm_until[OWNER], world.day + 360);
        check(&world);
    }

    /// Имущество продают, пока долг не погашен. Остальное снова принадлежит владельцу.
    #[test]
    fn property_of_a_bankrupt_goes_to_the_workers_until_they_are_paid() {
        let mut world = staffed(0);
        world.bots.price[Good::Clothes as usize][OWNER] = 1.0;
        world.bots.wage_due[FIRST] = 1000;
        world.pay_wages(OWNER).unwrap();
        let (buyer, own, before) = (world.bots.accounts[5], world.money(OWNER), world.money(FIRST));
        let sell = |world: &mut World, qty: Qty, cost: Money| {
            world.receive(buyer, OWNER, Good::Tools, qty, cost).unwrap();
            world.goods.hand_over(Good::Tools, OWNER, 5, qty).unwrap();
            world.settle_estates().unwrap();
        };
        sell(&mut world, 4 * UNIT, 700);
        assert_eq!((world.money(FIRST), world.money(OWNER)), (before + 700, own));
        assert_eq!(world.estate_left(Good::Tools, OWNER), 16 * UNIT);
        sell(&mut world, 3 * UNIT, 500);
        assert_eq!((world.money(FIRST), world.money(OWNER)), (before + 1000, own + 200));
        assert_eq!((world.estate_left(Good::Tools, OWNER), world.firm_money(OWNER)), (0, 0));
        sell(&mut world, UNIT, 100);
        assert_eq!(world.money(OWNER), own + 300);
        check(&world);
    }

    #[test]
    fn unpaid_debt_is_written_off_in_half_a_year() {
        let mut world = staffed(0);
        world.bots.price[Good::Clothes as usize][OWNER] = 1.0;
        world.bots.wage_due[FIRST] = 1000;
        world.pay_wages(OWNER).unwrap();
        world.day += 179;
        world.settle_estates().unwrap();
        assert_eq!(world.stats().firms.unwrap().debts, 1000);
        world.day += 1;
        world.settle_estates().unwrap();
        let stats = world.stats().firms.unwrap();
        assert_eq!((stats.debts, stats.written_off), (0, 1000));
        assert_eq!(world.own_shelf(Good::Tools, OWNER), 20 * UNIT);
        check(&world);
    }

    /// Полгода хуже, чем в одиночку: работников распускают, а деньги и инструменты достаются владельцу.
    #[test]
    fn owner_who_would_earn_more_alone_closes_the_firm() {
        let mut world = staffed(10_000);
        world.bots.income[OWNER] = 0.0;
        assert!(world.solo_income(OWNER) > 0.0);
        let wealth = world.wealth(OWNER);
        world.bots.wage_due[FIRST] = 1000;
        for month in 1..=6 {
            assert!(world.has_firm(OWNER), "месяц {month}");
            // Другие правила месяца здесь не проверяем.
            world.bots.sales[OWNER] = world.bots.capacity[OWNER];
            world.day += DAYS_PER_MONTH;
            world.review_firm(OWNER).unwrap();
        }
        assert!(!world.has_firm(OWNER) && world.is_jobless(FIRST));
        assert_eq!(world.closures()[0].reason, ClosureReason::Unprofitable);
        assert_eq!((world.firm_money(OWNER), world.money(OWNER)), (0, wealth - 1000));
        assert_eq!(world.goods.shop(Good::Tools, OWNER), 20 * UNIT);
        assert_eq!(world.own_shelf(Good::Tools, OWNER), 20 * UNIT);
        assert!(world.bots.estate[OWNER].is_none() && world.goods.depot(OWNER).is_empty());
        assert_eq!(world.bots.no_firm_until[OWNER], 0, "это не банкротство");
        check(&world);
    }

    #[test]
    fn firm_without_workers_and_vacancies_is_closed() {
        let mut world = workshop(10);
        open(&mut world, 100.0, 1000);
        world.bots.sales[OWNER] = 0.0;
        world.review_firm(OWNER).unwrap();
        assert_eq!(world.closures()[0].reason, ClosureReason::NeverHired);
        assert_eq!(world.firm_money(OWNER), 0);
        let mut world = staffed(100_000);
        world.dismiss(FIRST).unwrap();
        world.dismiss(SECOND).unwrap();
        world.bots.sales[OWNER] = 0.0;
        world.review_firm(OWNER).unwrap();
        assert_eq!(world.closures()[0].reason, ClosureReason::Deserted);
        check(&world);
    }

    /// Работнику, который ушёл сам, платят сразу, а чего не хватило – в день зарплаты.
    #[test]
    fn worker_who_leaves_is_paid() {
        let mut world = staffed(300);
        world.bots.wage_due[FIRST] = 500;
        let before = world.money(FIRST);
        world.change_profession(FIRST, Good::Food).unwrap();
        assert_eq!(world.money(FIRST), before + 300);
        assert_eq!(world.goods.depot(OWNER), &[Place { tools: 5 * UNIT, installed: 10 * UNIT }]);
        world.ledger.issue(world.bots.firm_account[OWNER], 1000).unwrap();
        world.pay_wages(OWNER).unwrap();
        assert_eq!(world.money(FIRST), before + 500);
        check(&world);
    }
}
