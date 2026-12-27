//! Наём: открытие фирмы, вакансии, ставка и поиск работы (раздел 7 описания).

use crate::firms::{ClosureReason, DepartureReason, Firm, Hire, NewPlace};
use crate::goods::{Qty, to_units};
use crate::rng::Purpose;
use crate::{DAYS_PER_MONTH, Good, Money, SimError, World};

/// Меньше этой ставка не бывает: от нуля она уже не выросла бы.
const MIN_WAGE: f64 = 1e-6;

/// Поиск работы.
impl World {
    /// Владельцы, которые сейчас ищут работника.
    pub(crate) fn vacancies(&self) -> Vec<usize> {
        let is_open = |firm: &Option<Firm>| firm.as_ref().is_some_and(|firm| firm.vacancy.is_some());
        (0..self.bots.len()).filter(|&bot| is_open(&self.bots.firm[bot])).collect()
    }

    /// Лучшее место из тех, что бот видит: несколько случайных вакансий, сначала в своём селе. Вместе с местом –
    /// сколько он там заработает за день, уже с учётом дороги.
    pub(crate) fn best_job(&self, bot: usize, vacancies: &[usize]) -> Option<(usize, f64)> {
        if vacancies.is_empty() {
            return None;
        }
        let home = self.home_village(bot);
        let foreign = |&&owner: &&usize| owner != bot && self.employer(bot) != Some(owner);
        let (mut near, mut far): (Vec<usize>, Vec<usize>) =
            vacancies.iter().filter(foreign).partition(|&&owner| self.home_village(owner) == home);
        let mut rng = self.rng(bot, Purpose::Vacancies);
        let mut best = None;
        for _ in 0..self.config.firms.vacancies_seen {
            let pool = if near.is_empty() { &mut far } else { &mut near };
            if pool.is_empty() {
                break;
            }
            let owner = pool.swap_remove(rng.below(pool.len()));
            let wage = self.offered_wage(bot, owner);
            if wage > best.map_or(0.0, |(_, wage)| wage) {
                best = Some((owner, wage));
            }
        }
        best
    }

    fn offered_wage(&self, bot: usize, owner: usize) -> f64 {
        let wage = self.bots.firm[owner].as_ref().map_or(0.0, |firm| firm.wage);
        let time = (1.0 - self.commute(bot, owner)).max(0.0);
        wage * self.craft(self.bots.profession[owner], bot) * time
    }

    pub(crate) fn apply(&mut self, bot: usize, owner: usize) {
        let firm = self.firm(owner);
        if !firm.applicants.contains(&(bot as u32)) {
            firm.applicants.push(bot as u32);
            firm.seekers += 1;
        }
    }

    /// Во сколько бот ценит монету неверного дохода от своего дела. Верная зарплата стоит ровно столько, сколько есть.
    pub(crate) fn own_business_worth(&self, bot: usize) -> f64 {
        let switches = &self.config.switches;
        if !switches.firms || !switches.wage_caution {
            return 1.0;
        }
        1.0 - self.config.firms.caution * (1.0 - self.bots.risk[bot])
    }

    /// Безработный раз в несколько дней смотрит вакансии. Чем дольше он без работы, тем на меньшее согласен.
    pub(crate) fn seek_jobs(&mut self, vacancies: &[usize]) {
        let config = &self.config.firms;
        let (every, kept) = (config.search_days, 1.0 - config.wish_decline);
        for bot in 0..self.bots.len() {
            if !self.is_jobless(bot) {
                continue;
            }
            self.bots.jobless_days[bot] += 1;
            let days = self.bots.jobless_days[bot];
            if days.is_multiple_of(DAYS_PER_MONTH) {
                self.bots.wished_wage[bot] *= kept;
            }
            if days.is_multiple_of(every)
                && let Some((owner, wage)) = self.best_job(bot, vacancies)
                && wage >= self.bots.wished_wage[bot]
            {
                self.apply(bot, owner);
            }
        }
    }
}

/// Что мешает мастеру без фирмы нанять первого работника. Нужно только для отчётов.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HiringBarrier {
    /// Товар не разбирают.
    NoDemand,
    /// Разбирают, но недавно.
    ShortDemand,
    /// Работник не окупится.
    DoesNotPay,
    /// Столько своих денег он не вложит.
    NoMoney,
    /// Не мешает ничего, осталось решиться.
    Ready,
}

impl HiringBarrier {
    pub const ALL: [Self; 5] =
        [Self::NoDemand, Self::ShortDemand, Self::DoesNotPay, Self::NoMoney, Self::Ready];

    pub fn key(self) -> &'static str {
        match self {
            Self::NoDemand => "no_demand",
            Self::ShortDemand => "short_demand",
            Self::DoesNotPay => "does_not_pay",
            Self::NoMoney => "no_money",
            Self::Ready => "ready",
        }
    }
}

impl World {
    /// `None` – у бота нет своего дела, в нём не нанимают или фирма уже есть.
    pub fn hiring_barrier(&self, bot: usize) -> Option<HiringBarrier> {
        if !self.may_hire(bot) || self.has_firm(bot) || self.is_training(bot) {
            return None;
        }
        if !self.sells_well(bot) {
            return Some(HiringBarrier::NoDemand);
        }
        if !self.needs_hands(bot) {
            return Some(HiringBarrier::ShortDemand);
        }
        let (place, stake) = self.first_place(bot, self.usual_wage(self.home_village(bot)));
        Some(match (place.pays_off, stake <= self.largest_stake(bot)) {
            (false, _) => HiringBarrier::DoesNotPay,
            (true, false) => HiringBarrier::NoMoney,
            (true, true) => HiringBarrier::Ready,
        })
    }
}

/// Из чего складывается решение о первом работнике у мастера, чей товар разбирают. Деньги – за день. Нужно только
/// для отчётов.
#[derive(Clone, Copy, Debug)]
pub struct NewcomerCase {
    /// Цена вещи качества 1 и доля сделанного, которую мастер продаёт.
    pub price: f64,
    pub share: f64,
    /// Место, которое получил бы новичок, его выручка и вклад, то есть она же минус износ.
    pub tools: f64,
    pub machines: u32,
    pub revenue: f64,
    pub contribution: f64,
    /// Ставка села и средний доход на единицу силы у мастеров того же дела.
    pub wage: f64,
    pub trade_wage: f64,
    /// Сам мастер: инструменты, машины, талант с опытом, доход.
    pub own_tools: f64,
    pub own_machines: u32,
    pub own_craft: f64,
    pub own_income: f64,
    /// Окупится ли новичок сейчас и если изменить что-то одно, по порядку `NewcomerCase::CHANGES`.
    pub pays_off: [bool; NewcomerCase::CHANGES.len()],
}

impl NewcomerCase {
    /// Как есть; место такое же, как у мастера; продаётся всё сделанное; новичок так же силён, как мастер;
    /// ставка по доходам в этом же деле; хватает и того, что вклад не меньше ставки.
    pub const CHANGES: [&str; 6] =
        ["as_is", "own_place", "all_sold", "own_strength", "trade_wage", "no_margin"];
}

impl World {
    /// `None` – у мастера уже есть фирма, в его деле не нанимают или товар не разбирают.
    pub fn newcomer_case(&self, bot: usize) -> Option<NewcomerCase> {
        if !self.may_hire(bot) || self.has_firm(bot) || self.is_training(bot) || !self.needs_hands(bot) {
            return None;
        }
        let good = self.bots.profession[bot];
        let (wage, share) = (self.usual_wage(self.home_village(bot)), self.steady_share(bot));
        let peers = |&other: &usize| self.own_trade(other) == Some(good) && !self.is_training(other);
        let (income, strength) = (0..self.bots.len()).filter(peers).fold((0.0, 0.0), |sums, other| {
            (sums.0 + self.bots.income[other], sums.1 + self.craft(good, other))
        });
        let trade_wage = (income / strength).max(MIN_WAGE);
        let (tools, machines) = (to_units(self.goods.own(Good::Tools, bot)), self.machines(bot));
        let usual = self.config.talent.mean;
        let own_craft = self.craft(good, bot);
        let place = self.new_place(bot, wage, share);
        Some(NewcomerCase {
            price: self.making_price(bot) / self.bots.quality[bot],
            share,
            tools: place.tools,
            machines: place.machines,
            revenue: place.revenue,
            contribution: place.contribution,
            wage,
            trade_wage,
            own_tools: tools,
            own_machines: machines,
            own_craft,
            own_income: self.bots.income[bot],
            pays_off: [
                place.pays_off,
                self.place_with(bot, usual, wage, share, (tools, machines)).pays_off,
                self.new_place(bot, wage, 1.0).pays_off,
                self.place_for(bot, own_craft, wage, share).pays_off,
                self.new_place(bot, trade_wage, share).pays_off,
                place.contribution > wage * usual,
            ],
        })
    }
}

/// Решения владельца.
impl World {
    /// Вечер фирм: выплаты и наём раз в несколько дней, остальное – раз в месяц, в день решений владельца.
    pub(crate) fn run_firms(&mut self, vacancies: &[usize]) -> Result<(), SimError> {
        if !self.config.switches.firms {
            return Ok(());
        }
        self.seek_jobs(vacancies);
        for bot in 0..self.bots.len() {
            if !self.has_firm(bot) {
                if self.is_decision_day(bot) {
                    self.consider_firm(bot)?;
                }
                continue;
            }
            let pay_days = self.config.firms.pay_days;
            if self.day % pay_days == bot as u32 % pay_days {
                self.pay_wages(bot)?;
                if self.has_firm(bot) {
                    self.choose_applicant(bot)?;
                }
            }
            if self.has_firm(bot) && self.is_review_day(bot) {
                self.review_firm(bot)?;
            }
        }
        self.settle_estates()
    }

    /// Не хватает ли делу рук. Один удачный месяц ещё ничего не значит, поэтому товар должны разбирать давно.
    fn needs_hands(&self, owner: usize) -> bool {
        self.sells_well(owner) && (!self.config.switches.steady_hiring || self.sells_steadily(owner))
    }

    /// Разбирают ли товар в среднем за `steady_days`. Продажи сравнивают с нынешним выпуском всего дела: после найма
    /// ждут, пока они дорастут до новой команды. Больных считают здоровыми, иначе хватало бы и проболеть день решения.
    pub(crate) fn sells_steadily(&self, owner: usize) -> bool {
        let usual = self.config.pricing.search.usual_sales * self.business_output(owner);
        self.bots.work_days[owner] >= self.config.firms.steady_days && self.bots.steady_sales[owner] >= usual
    }

    /// Своё ли у бота дело и берут ли в такое работников.
    pub(crate) fn may_hire(&self, bot: usize) -> bool {
        self.works_for_self(bot) && !matches!(self.bots.profession[bot], Good::Shows | Good::Trade)
    }

    /// Мастер думает о первом работнике.
    fn consider_firm(&mut self, bot: usize) -> Result<(), SimError> {
        let chance = self.config.firms.open_chance * self.bots.ambition[bot] * self.bots.risk[bot];
        if !self.may_hire(bot)
            || self.day < self.bots.no_firm_until[bot]
            || self.bots.estate[bot].is_some()
            || !self.needs_hands(bot)
            || self.rng(bot, Purpose::FirmOpening).uniform() >= chance
        {
            return Ok(());
        }
        let wage = self.usual_wage(self.home_village(bot));
        let (place, stake) = self.first_place(bot, wage);
        if !place.pays_off || stake > self.largest_stake(bot) {
            return Ok(());
        }
        self.bots.tool_savings[bot] = Default::default();
        self.bots.firm[bot] =
            Some(Firm { opened_on: self.day, wage, vacancy: Some(self.day), ..Firm::default() });
        self.plan_place(bot, place);
        self.month.firms_opened += 1;
        self.invest(bot, stake.ceil() as Money)
    }

    /// Место для первого работника и сколько денег нужно, чтобы открыть фирму.
    fn first_place(&self, bot: usize, wage: f64) -> (NewPlace, f64) {
        let place = self.new_place(bot, wage, self.steady_share(bot));
        (place, place.cost + self.newcomer_reserve(wage))
    }

    /// Первая ставка: средний доход работающих жителей села на единицу их средней силы.
    fn usual_wage(&self, village: usize) -> f64 {
        let works = |&bot: &usize| !self.is_training(bot) && !self.is_jobless(bot);
        let here = |&bot: &usize| !self.config.switches.distance || self.home_village(bot) == village;
        let (income, strength) =
            (0..self.bots.len()).filter(works).filter(here).fold((0.0, 0.0), |(income, strength), bot| {
                (income + self.bots.income[bot], strength + self.craft(self.bots.profession[bot], bot))
            });
        (income / strength).max(MIN_WAGE)
    }

    /// Запас на зарплату обычному новичку.
    fn newcomer_reserve(&self, wage: f64) -> f64 {
        self.config.firms.start_wages * wage * self.config.talent.mean
    }

    fn plan_place(&mut self, owner: usize, place: NewPlace) {
        let firm = self.firm(owner);
        (firm.place_fund, firm.place_machines) = (place.cost as Money, place.machines);
    }

    /// Из желающих фирма берёт сильнейшего.
    fn choose_applicant(&mut self, owner: usize) -> Result<(), SimError> {
        let applicants = std::mem::take(&mut self.firm(owner).applicants);
        let good = self.bots.profession[owner];
        let strength = |bot: usize| self.craft(good, bot) * (1.0 - self.commute(bot, owner));
        let best = applicants
            .into_iter()
            .map(|bot| bot as usize)
            // За эти дни желающий мог найти другое место или открыть своё дело.
            .filter(|&bot| !self.is_training(bot) && !self.has_firm(bot) && self.employer(bot) != Some(owner))
            .max_by(|&a, &b| strength(a).total_cmp(&strength(b)));
        if let Some(bot) = best
            && self.firm(owner).vacancy.is_some()
        {
            self.hire(bot, owner)?;
        }
        Ok(())
    }

    /// Бот бросает прежнее дело или место и со следующего утра работает на фирму.
    pub(crate) fn hire(&mut self, bot: usize, owner: usize) -> Result<(), SimError> {
        let good = self.bots.profession[owner];
        self.note_departure(bot, DepartureReason::OtherFirm);
        self.wind_up(bot)?;
        self.goods.take_place(bot, owner);
        let is_first = self.firm(owner).most_workers == 0;
        self.hires.push(Hire { owner, worker: bot, is_first });
        let wage = self.firm(owner).wage;
        let firm = self.firm(owner);
        firm.vacancy = None;
        let machines = firm.place_machines;
        firm.workers.push(bot as u32);
        firm.most_workers = firm.most_workers.max(firm.workers.len() as u32);
        self.start_anew(bot, good);
        self.bots.wage[bot] = wage;
        self.bots.promised_machines[bot] = machines;
        self.bots.machine_goal[bot] = self.machines(bot) < machines;
        self.bots.employer[bot] = Some(owner as u32);
        Ok(())
    }

    /// Месячный день владельца: ставка, сокращение, закрытие, новая вакансия и прибыль.
    pub(crate) fn review_firm(&mut self, owner: usize) -> Result<(), SimError> {
        self.review_wage(owner);
        self.review_staff(owner)?;
        if self.is_worse_than_alone(owner) {
            return self.close_firm(owner, ClosureReason::Unprofitable);
        }
        self.review_vacancy(owner);
        let firm = self.firm(owner);
        if firm.workers.is_empty() && firm.vacancy.is_none() {
            let reason =
                if firm.most_workers == 0 { ClosureReason::NeverHired } else { ClosureReason::Deserted };
            return self.close_firm(owner, reason);
        }
        self.take_profit(owner)
    }

    /// Фирма ищет ставку на ощупь: никто не идёт – повышает, желающих много или работник не окупается – снижает.
    fn review_wage(&mut self, owner: usize) {
        let config = self.config.firms.clone();
        let day = self.day;
        let worth = self.worth_of_strength(owner);
        let cuts = self.config.switches.wage_cuts;
        let firm = self.firm(owner);
        let is_empty = firm.vacancy.is_some_and(|since| day - since >= DAYS_PER_MONTH);
        if is_empty {
            firm.wage *= 1.0 + config.wage_raise;
        } else if firm.seekers > config.crowd {
            firm.wage *= 1.0 - config.wage_trim;
        }
        firm.seekers = 0;
        if worth < firm.wage {
            firm.wage = worth.max(firm.wage * (1.0 - config.wage_step));
        }
        firm.wage = firm.wage.max(MIN_WAGE);
        let wage = firm.wage;
        for worker in firm.workers.clone() {
            let own = &mut self.bots.wage[worker as usize];
            *own = if cuts { wage } else { own.max(wage) };
        }
    }

    /// Сколько приносит единица силы: у нынешних работников вместе, а без них – у обычного новичка.
    fn worth_of_strength(&self, owner: usize) -> f64 {
        let good = self.bots.profession[owner];
        let own = |worker: usize| self.craft(good, worker) * self.hands_time(worker);
        let strength = self.staff(owner).iter().fold(0.0, |sum, &worker| sum + own(worker as usize));
        if strength > 0.0 {
            return self.staff_contribution(owner) / strength;
        }
        let wage = self.bots.firm[owner].as_ref().map_or(0.0, |firm| firm.wage);
        self.new_place(owner, wage, self.sold_share(owner)).contribution / self.config.talent.mean
    }

    /// Сокращение: работники вместе давно не окупаются или товар залежался. По одному в месяц, начиная с того, без
    /// кого дело потеряет меньше всего.
    fn review_staff(&mut self, owner: usize) -> Result<(), SimError> {
        let gain = |worker: usize| self.contribution(worker) - self.daily_wage(worker);
        let staff: Vec<(usize, f64)> =
            self.staff(owner).iter().map(|&worker| (worker as usize, gain(worker as usize))).collect();
        let is_loss = self.staff_contribution(owner) - self.payroll(owner) < -MIN_WAGE;
        let is_stale = self.lies_stale(self.bots.profession[owner], owner);
        let patience = self.config.firms.bad_months;
        let firm = self.firm(owner);
        firm.bad_months = if is_loss { firm.bad_months + 1 } else { 0 };
        if firm.bad_months < patience && !is_stale {
            return Ok(());
        }
        match staff.into_iter().min_by(|a, b| a.1.total_cmp(&b.1)) {
            Some((worst, _)) => {
                let reason = if is_stale { DepartureReason::Stale } else { DepartureReason::Loss };
                self.note_departure(worst, reason);
                self.dismiss(worst)
            }
            None => Ok(()),
        }
    }

    /// Полгода подряд владелец получает меньше, чем получал бы один.
    fn is_worse_than_alone(&mut self, owner: usize) -> bool {
        let is_poor = !self.staff(owner).is_empty() && self.bots.income[owner] < self.solo_income(owner);
        let patience = self.config.firms.poor_months;
        let firm = self.firm(owner);
        firm.poor_months = if is_poor { firm.poor_months + 1 } else { 0 };
        firm.poor_months >= patience
    }

    /// Сколько владелец зарабатывал бы без работников: продавал бы то, что успевает сделать сам.
    pub(crate) fn solo_income(&self, owner: usize) -> f64 {
        let output = self.full_output(owner) * self.health(owner);
        let sold = output.min(self.bots.sales[owner]);
        let share = if output > 0.0 { sold / output } else { 0.0 };
        sold * self.making_price(owner) - self.wear_cost(owner, share)
    }

    /// Нужен ли ещё один работник и хватает ли на него денег. Если нужен, а денег мало, фирма копит.
    fn review_vacancy(&mut self, owner: usize) {
        let wage = self.firm(owner).wage;
        let team = self.staff(owner).len() + 1;
        let has_time = self.config.firms.manage_days * team as f64 <= 1.0 + 1e-9;
        let place = self.new_place(owner, wage, self.steady_share(owner));
        let is_needed = has_time && self.needs_hands(owner) && place.pays_off;
        let opened = self.firm(owner).vacancy.take();
        let is_affordable = self.free_money(owner) >= place.cost + self.newcomer_reserve(wage);
        let day = self.day;
        let firm = self.firm(owner);
        firm.is_growing = is_needed;
        if is_needed && is_affordable {
            firm.vacancy = opened.or(Some(day));
            self.plan_place(owner, place);
        } else {
            firm.applicants.clear();
        }
    }

    /// Всё сверх запаса на зарплаты и отложенного на место и машины – владельцу.
    fn take_profit(&mut self, owner: usize) -> Result<(), SimError> {
        let firm = self.firm(owner);
        let (wage, is_growing, has_vacancy) = (firm.wage, firm.is_growing, firm.vacancy.is_some());
        // Запас на зарплату тому, кого уже ищут, вычтен из свободных денег.
        let newcomer = if is_growing && !has_vacancy { self.newcomer_reserve(wage) } else { 0.0 };
        let place = if is_growing { self.new_place(owner, wage, self.steady_share(owner)).cost } else { 0.0 };
        let machines: Qty = self.team(owner).map(|bot| self.missing_for_place(bot)).sum();
        let machines = to_units(machines) * self.local_price(Good::Tools, owner);
        let place = place + newcomer;
        let profit = (self.free_money(owner) - place - machines) as Money;
        if profit > 0 {
            self.ledger.transfer(self.bots.firm_account[owner], self.bots.accounts[owner], profit)?;
        }
        Ok(())
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::WorldConfig;
    use crate::config::{default_config, village_config};
    use crate::goods::to_qty;

    pub const OWNER: usize = 0;
    pub const FIRST: usize = 1;

    /// Портной с деньгами и портные вокруг, все одинаково сильны. Рынок один, товар портного разбирают.
    pub fn workshop(bots: u32) -> World {
        let mut config = default_config();
        config.switches.firms = true;
        world_of(config, bots, Good::Clothes)
    }

    pub fn world_of(mut config: WorldConfig, bots: u32, good: Good) -> World {
        config.population = bots;
        let mut world = World::new(config).unwrap();
        world.day = 100;
        world.bots.profession.fill(good);
        world.bots.talent.iter_mut().for_each(|talent| talent.fill(1.0));
        world.bots.work_days.fill(1000);
        world.bots.income.fill(300.0);
        world.bots.risk.fill(0.5);
        world.bots.reach.fill(20.0);
        for bot in 0..bots as usize {
            world.bots.price[good as usize][bot] = 3000.0;
            world.bots.capacity[bot] = world.full_output(bot);
            world.bots.sales[bot] = world.bots.capacity[bot];
            world.bots.steady_sales[bot] = world.bots.capacity[bot];
        }
        world
    }

    /// Открывает фирму с такими деньгами и ставкой.
    pub fn open(world: &mut World, wage: f64, money: Money) {
        world.bots.firm[OWNER] =
            Some(Firm { opened_on: world.day, wage, vacancy: Some(world.day), ..Firm::default() });
        world.ledger.issue(world.bots.accounts[OWNER], money).unwrap();
        world.invest(OWNER, money).unwrap();
    }

    pub fn check(world: &World) {
        world.ledger.verify().unwrap();
        world.goods.verify().unwrap();
    }

    #[test]
    fn rate_rises_when_nobody_comes_and_falls_when_many_do() {
        let mut world = workshop(10);
        open(&mut world, 100.0, 1_000_000);
        world.day += DAYS_PER_MONTH;
        world.review_wage(OWNER);
        assert!((world.firm(OWNER).wage - 102.0).abs() < 1e-9, "месяц никто не идёт");
        world.firm(OWNER).vacancy = None;
        world.firm(OWNER).seekers = 3;
        world.review_wage(OWNER);
        assert!((world.firm(OWNER).wage - 102.0).abs() < 1e-9, "троих мало, чтобы снижать");
        world.firm(OWNER).seekers = 4;
        world.review_wage(OWNER);
        assert!((world.firm(OWNER).wage - 102.0 * 0.99).abs() < 1e-9);
        assert_eq!(world.firm(OWNER).seekers, 0, "счёт начинается заново");
    }

    #[test]
    fn rate_follows_the_contribution_down_by_small_steps() {
        for cuts in [true, false] {
            let mut world = workshop(10);
            world.config.switches.wage_cuts = cuts;
            open(&mut world, 100.0, 1_000_000);
            world.hire(FIRST, OWNER).unwrap();
            let worth = world.contribution(FIRST);
            world.firm(OWNER).wage = worth * 1.05;
            world.bots.wage[FIRST] = worth * 1.05;
            world.review_wage(OWNER);
            assert!((world.firm(OWNER).wage / worth - 1.0).abs() < 1e-9, "до вклада");
            let expected = if cuts { worth } else { worth * 1.05 };
            assert!((world.bots.wage[FIRST] / expected - 1.0).abs() < 1e-9, "wage_cuts = {cuts}");
            world.firm(OWNER).wage = worth * 2.0;
            world.review_wage(OWNER);
            assert!((world.firm(OWNER).wage / (worth * 1.8) - 1.0).abs() < 1e-9, "не больше десятой части");
        }
    }

    #[test]
    fn firm_opens_only_when_a_worker_pays_off_and_there_is_money() {
        let opens = |change: fn(&mut World)| {
            let mut world = workshop(10);
            world.config.firms.open_chance = 1.0;
            (world.bots.ambition[OWNER], world.bots.risk[OWNER]) = (1.0, 1.0);
            world.bots.income.fill(100.0);
            change(&mut world);
            let is_ready = world.hiring_barrier(OWNER) == Some(HiringBarrier::Ready);
            let money = world.wealth(OWNER);
            world.consider_firm(OWNER).unwrap();
            check(&world);
            assert_eq!(world.wealth(OWNER), money, "деньги только сменили счёт");
            // Запрет после банкротства причиной не считается.
            assert!(is_ready == world.has_firm(OWNER) || world.bots.no_firm_until[OWNER] > world.day);
            world.has_firm(OWNER)
        };
        assert!(opens(|_| ()));
        assert!(!opens(|world| world.bots.income.fill(5000.0)), "работник дороже, чем принесёт");
        assert!(!opens(|world| world.bots.sales[OWNER] *= 0.5), "товар не разбирают");
        assert!(!opens(|world| world.bots.risk[OWNER] = 0.001), "рискнуть готов только мелочью");
        assert!(!opens(|world| world.bots.no_firm_until[OWNER] = 200), "недавно разорился");
        assert!(!opens(|world| world.bots.profession[OWNER] = Good::Shows), "артист один");
    }

    /// Окупаемость нового места растёт с машинами, но только если их считают.
    #[test]
    fn new_place_gets_as_many_machines_as_the_worker_needs() {
        let mut world = workshop(10);
        let bare = world.new_place(OWNER, 1.0, 1.0);
        assert!(bare.pays_off && bare.machines == 0 && bare.cost > 0.0);
        let wage = bare.contribution / 1.2;
        let equipped = world.new_place(OWNER, wage, 1.0);
        assert!(equipped.pays_off && equipped.machines == 1, "{equipped:?}");
        assert!(equipped.cost >= bare.cost + 10.0 * world.local_price(Good::Tools, OWNER));
        world.config.switches.place_machines = false;
        assert!(!world.new_place(OWNER, wage, 1.0).pays_off);
    }

    /// Опытные мастера поднимают ставку, а вклад новичка от их опыта не растёт.
    #[test]
    fn newcomer_case_shows_what_would_make_him_pay_off() {
        let mut world = workshop(10);
        world.bots.income.fill(100.0);
        let case = world.newcomer_case(OWNER).unwrap();
        assert!(case.pays_off.iter().all(|&pays| pays), "{case:?}");
        assert!((case.wage - 100.0).abs() < 1e-9 && (case.trade_wage - 100.0).abs() < 1e-9);
        world.bots.skill[Good::Clothes as usize].fill(1.0);
        world.bots.income.fill(case.contribution * 2.0 * 3.0);
        world.config.switches.place_machines = false;
        let case = world.newcomer_case(OWNER).unwrap();
        assert!((case.own_craft - 3.0).abs() < 1e-9);
        assert!(!case.pays_off[0] && case.contribution < case.wage, "{case:?}");
        world.bots.sales[OWNER] = 0.0;
        assert!(world.newcomer_case(OWNER).is_none(), "товар не разбирают");
    }

    #[test]
    fn strongest_applicant_is_hired_and_keeps_his_own_tools() {
        let mut world = workshop(10);
        open(&mut world, 100.0, 1_000_000);
        world.bots.talent[Good::Clothes as usize][5] = 1.5;
        for bot in [3, 5, 4] {
            world.apply(bot, OWNER);
        }
        world.apply(5, OWNER);
        assert_eq!(world.firm(OWNER).seekers, 3, "дважды не считают");
        let own = world.goods.own(Good::Tools, 5);
        world.choose_applicant(OWNER).unwrap();
        assert_eq!((world.employer(5), world.staff(OWNER)), (Some(OWNER), &[5][..]));
        assert!(world.firm(OWNER).vacancy.is_none() && !world.is_training(5));
        assert_eq!((world.goods.own(Good::Tools, 5), world.goods.stashed(5)), (0, own), "место ещё пустое");
        check(&world);
        world.change_profession(5, Good::Clothes).unwrap();
        assert_eq!((world.goods.own(Good::Tools, 5), world.employer(5)), (own, None));
        assert!(!world.is_training(5), "своё ремесло он знает");
        check(&world);
    }

    /// Бот сначала спрашивает в своём селе, а дорогу вычитает из зарплаты.
    #[test]
    fn far_job_pays_less_and_home_village_is_asked_first() {
        let mut config = village_config();
        config.switches.firms = true;
        config.firms.vacancies_seen = 1;
        let mut world = world_of(config, 1000, Good::Clothes);
        let far = (0..1000).find(|&bot| world.home_village(bot) == 5).unwrap();
        let near = (2..1000).find(|&bot| world.home_village(bot) == world.home_village(FIRST)).unwrap();
        for owner in [near, far] {
            world.bots.firm[owner] = Some(Firm { wage: 100.0, vacancy: Some(1), ..Firm::default() });
        }
        let vacancies = world.vacancies();
        assert_eq!(vacancies.len(), 2);
        for day in 100..130 {
            world.day = day;
            let (owner, wage) = world.best_job(FIRST, &vacancies).unwrap();
            assert!(owner == near && (wage - 100.0).abs() < 1e-9);
        }
        let road = world.commute(FIRST, far);
        assert!(road > 0.0 && (world.offered_wage(FIRST, far) - 100.0 * (1.0 - road)).abs() < 1e-9);
    }

    #[test]
    fn cautious_bot_values_a_sure_wage() {
        let mut world = workshop(3);
        world.bots.risk = vec![0.0, 1.0, 0.5];
        let worth = [0, 1, 2].map(|bot| world.own_business_worth(bot));
        assert_eq!(worth, [0.7, 1.0, 0.85]);
        world.config.switches.wage_caution = false;
        assert_eq!(world.own_business_worth(0), 1.0);
    }

    /// Со временем безработный согласен на меньшее.
    #[test]
    fn jobless_bot_lowers_his_wish_until_he_finds_a_job() {
        let mut world = workshop(10);
        open(&mut world, 200.0, 1_000_000);
        world.hire(FIRST, OWNER).unwrap();
        world.dismiss(FIRST).unwrap();
        assert!(world.is_jobless(FIRST) && world.employer(FIRST).is_none());
        assert_eq!(world.bots.wished_wage[FIRST], 200.0);
        (world.firm(OWNER).vacancy, world.firm(OWNER).wage) = (Some(world.day), 170.0);
        let mut days = 0;
        while world.firm(OWNER).applicants.is_empty() {
            world.seek_jobs(&[OWNER]);
            days += 1;
            assert!(days < 100);
        }
        assert_eq!(days, 60, "через два месяца он хочет 162");
        world.choose_applicant(OWNER).unwrap();
        assert!(world.employer(FIRST) == Some(OWNER) && !world.is_jobless(FIRST));
    }

    /// Безработный ничего не делает и не получает, а в прежнее ремесло возвращается без учёбы.
    #[test]
    fn jobless_bot_makes_nothing_and_may_start_his_own_business() {
        let mut world = workshop(10);
        open(&mut world, 200.0, 1_000_000);
        world.hire(FIRST, OWNER).unwrap();
        world.dismiss(FIRST).unwrap();
        let (food, money) = (world.goods.own(Good::Food, FIRST), world.money(FIRST));
        world.config.switches.career_change = false;
        for _ in 0..5 {
            world.step().unwrap();
            assert_eq!((world.bots.made_today[FIRST], world.bots.income_today[FIRST]), (0, 0.0));
        }
        assert!(world.goods.own(Good::Food, FIRST) < food && world.money(FIRST) <= money);
        assert_eq!(world.goods.shop(Good::Clothes, FIRST), 0);
        world.change_profession(FIRST, Good::Clothes).unwrap();
        assert!(!world.is_jobless(FIRST) && !world.is_training(FIRST));
        world.step().unwrap();
        assert!(world.goods.shop(Good::Clothes, FIRST) + world.goods.own(Good::Clothes, FIRST) > 0);
    }

    #[test]
    fn profit_above_the_reserve_goes_to_the_owner() {
        let mut world = workshop(10);
        open(&mut world, 100.0, 1_000_000);
        world.hire(FIRST, OWNER).unwrap();
        world.bots.promised_machines[FIRST] = 0;
        world.take_profit(OWNER).unwrap();
        assert_eq!(world.firm_money(OWNER), 9_000, "зарплата за 90 дней");
        check(&world);
        world.take_profit(OWNER).unwrap();
        assert_eq!(world.firm_money(OWNER), 9_000);
        // На обещанную машину нужны ещё десять инструментов.
        let machine = (10.0 * world.local_price(Good::Tools, OWNER)) as Money;
        world.ledger.issue(world.bots.firm_account[OWNER], machine + 500).unwrap();
        world.bots.promised_machines[FIRST] = 1;
        let before = world.money(OWNER);
        world.take_profit(OWNER).unwrap();
        assert_eq!(world.money(OWNER) - before, 500);
    }

    /// Каждый работник ускоряет всех, но раздать можно только то, что они приносят вместе: иначе владельцу
    /// останется меньше, чем он заработал бы один.
    #[test]
    fn firm_never_pays_more_than_its_workers_bring_together() {
        let mut world = workshop(10);
        world.config.switches.division = true;
        open(&mut world, 1.0, 100_000_000);
        for bot in 1..=4 {
            world.hire(bot, OWNER).unwrap();
            world.goods.forage(Good::Tools, bot, 8 * crate::goods::UNIT).unwrap();
        }
        let together = world.staff_contribution(OWNER);
        let one_by_one: f64 = (1..=4).map(|bot| world.contribution(bot)).sum();
        // Ставка, при которой каждый по отдельности ещё окупается, а все вместе – нет.
        let wage = (together + one_by_one) / 2.0 / 4.0;
        world.firm(OWNER).wage = wage;
        world.bots.wage[1..=4].fill(wage);
        assert!((1..=4).all(|bot| world.contribution(bot) > world.daily_wage(bot)));
        world.review_staff(OWNER).unwrap();
        assert_eq!(world.firm(OWNER).bad_months, 1);
        for _ in 0..12 {
            world.review_wage(OWNER);
        }
        assert!((world.payroll(OWNER) / together - 1.0).abs() < 1e-9);
        world.review_staff(OWNER).unwrap();
        assert_eq!((world.firm(OWNER).bad_months, world.staff(OWNER).len()), (0, 4));
        let alone = world.full_output(OWNER) * world.making_price(OWNER) - world.wear_cost(OWNER, 1.0);
        let wear: f64 = world.team(OWNER).map(|bot| world.wear_cost(bot, world.hands_time(bot))).sum();
        let earned = world.business_output(OWNER) * world.making_price(OWNER) - wear;
        assert!((earned - world.payroll(OWNER) - alone).abs() < 1e-6 * alone, "владельцу – как одному");
    }

    /// С разделением труда окупается и новичок, который сам приносит меньше ставки.
    #[test]
    fn newcomer_may_pay_off_by_helping_the_owner() {
        let mut world = workshop(10);
        world.config.switches.place_machines = false;
        world.bots.skill[Good::Clothes as usize][OWNER] = 1.0;
        let wage = world.new_place(OWNER, 1.0, 1.0).contribution;
        assert!(!world.new_place(OWNER, wage, 1.0).pays_off);
        world.config.switches.division = true;
        assert!(world.new_place(OWNER, wage, 1.0).pays_off);
        // А врачу помощник ничего не ускорит, только отнимет время.
        world.config.division.clothes = 0.0;
        assert!(world.new_place(OWNER, wage, 1.0).contribution < wage);
    }

    #[test]
    fn worst_worker_goes_first_when_goods_lie_or_workers_do_not_pay_off() {
        let staffed = || {
            let mut world = workshop(10);
            open(&mut world, 10.0, 1_000_000);
            for bot in [1, 2, 3] {
                world.hire(bot, OWNER).unwrap();
                // Кому платят больше других, тот и невыгоден.
                world.bots.wage[bot] = if bot == 2 { 20.0 } else { 10.0 };
            }
            world
        };
        let mut world = staffed();
        world.review_staff(OWNER).unwrap();
        assert_eq!(world.staff(OWNER).len(), 3, "все окупаются");
        world.bots.unsold_days[Good::Clothes as usize][OWNER] = 14;
        world.review_staff(OWNER).unwrap();
        assert_eq!(world.staff(OWNER), &[1, 3], "товар залежался");
        assert_eq!(
            world.departures().last().map(|left| (left.worker, left.reason)),
            Some((2, DepartureReason::Stale))
        );
        assert!(world.is_jobless(2));

        let mut world = staffed();
        world.bots.price[Good::Clothes as usize][OWNER] = 1.0;
        for month in 1..=2 {
            world.review_staff(OWNER).unwrap();
            assert_eq!(world.staff(OWNER).len(), 3, "терпят, месяц {month}");
        }
        world.review_staff(OWNER).unwrap();
        assert_eq!(world.staff(OWNER), &[1, 3]);
        assert_eq!(world.departures().last().map(|left| left.reason), Some(DepartureReason::Loss));
        check(&world);
    }

    /// Каждый день у портного покупают такую долю того, что он успевает сделать один.
    fn sell(world: &mut World, days: u32, share: f64) {
        let sold = to_qty(world.full_output(OWNER) * share);
        for _ in 0..days {
            world.bots.taken_today[OWNER] = sold;
            world.update_incomes();
        }
    }

    /// Портной, который только начал своё дело.
    fn beginner(steady_hiring: bool) -> World {
        let mut world = workshop(10);
        world.config.switches.steady_hiring = steady_hiring;
        world.start_anew(OWNER, Good::Clothes);
        world
    }

    #[test]
    fn nobody_is_hired_on_a_short_rise_of_sales() {
        for (steady, share, expected) in [(true, 0.3, false), (false, 0.3, true), (true, 0.9, true)] {
            let mut world = beginner(steady);
            sell(&mut world, 200, share);
            sell(&mut world, 30, 1.2);
            assert!(world.sells_well(OWNER));
            assert_eq!(world.needs_hands(OWNER), expected, "steady_hiring = {steady}, раньше брали {share}");
        }
        let mut world = beginner(true);
        sell(&mut world, 89, 1.0);
        assert!(!world.needs_hands(OWNER), "делу нет трёх месяцев");
        sell(&mut world, 1, 1.0);
        assert!(world.needs_hands(OWNER));
        world.start_anew(OWNER, Good::Food);
        assert_eq!(world.bots.steady_sales[OWNER], 0.0, "в новом деле счёт начинается заново");
    }

    /// После найма дело может сделать больше, и следующего ждут, пока столько же не станут покупать.
    #[test]
    fn next_worker_waits_until_sales_reach_the_new_team() {
        let mut world = beginner(true);
        sell(&mut world, 120, 1.0);
        open(&mut world, 1.0, 100_000_000);
        world.hire(FIRST, OWNER).unwrap();
        // Пока место не оборудовано, новичок почти ничего не делает.
        let tools = world.goods.own(Good::Tools, OWNER);
        world.goods.forage(Good::Tools, OWNER, tools).unwrap();
        world.goods.equip(OWNER, FIRST, tools).unwrap();
        assert!(!world.needs_hands(OWNER), "выпуск вырос сразу, а продажи – нет");
        let months = |world: &mut World, share: f64| {
            (1..=12).find(|_| {
                sell(world, DAYS_PER_MONTH, share);
                world.needs_hands(OWNER)
            })
        };
        assert_eq!(months(&mut world, 1.0), None, "покупателей не прибавилось");
        let team = world.business_output(OWNER) / world.full_output(OWNER);
        let waited = months(&mut world, team).expect("продажи доросли");
        assert!((2..=4).contains(&waited), "{waited}");
    }

    /// Окупаемость места считают по меньшей доле проданного, а ставку и увольнение – по-прежнему.
    #[test]
    fn place_is_judged_by_the_smaller_share_of_sales() {
        let mut world = workshop(10);
        world.config.switches.steady_hiring = true;
        let output = world.business_output(OWNER);
        (world.bots.sales[OWNER], world.bots.capacity[OWNER]) = (0.9 * output, output);
        world.bots.steady_sales[OWNER] = 0.6 * output;
        assert!((world.steady_share(OWNER) - 0.6).abs() < 1e-9);
        assert!((world.sold_share(OWNER) - 0.9).abs() < 1e-9);
        world.bots.steady_sales[OWNER] = output;
        assert!((world.steady_share(OWNER) - 0.9).abs() < 1e-9);
        world.bots.steady_sales[OWNER] = 0.6 * output;
        world.config.switches.steady_hiring = false;
        assert!((world.steady_share(OWNER) - 0.9).abs() < 1e-9);
    }

    /// Больше двадцати человек не удержать: на них ушёл бы весь день.
    #[test]
    fn owner_has_time_for_twenty_workers() {
        let mut world = workshop(30);
        open(&mut world, 1.0, 100_000_000);
        for bot in 1..=20 {
            // Продажи каждый раз успевают дорасти до новой команды.
            world.bots.steady_sales[OWNER] = world.business_output(OWNER);
            world.firm(OWNER).vacancy = None;
            world.review_vacancy(OWNER);
            assert!(world.firm(OWNER).vacancy.is_some(), "нужен работник номер {bot}");
            world.hire(bot, OWNER).unwrap();
        }
        assert!(world.hands_time(OWNER) < 1e-9);
        world.review_vacancy(OWNER);
        assert!(world.firm(OWNER).vacancy.is_none());
    }
}
