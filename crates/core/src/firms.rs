//! Фирма: дело мастера, у которого есть работники (раздел 7 описания). Здесь её счёт, рабочие места, выпуск
//! и зарплаты. Наём – в `hiring`, закрытие и долги – в `bankruptcy`.

use serde::{Deserialize, Serialize};

use crate::goods::{Qty, UNIT, to_qty, to_units};
use crate::market::Fair;
use crate::math::pow;
use crate::rng::Rng;
use crate::{AccountId, Good, Money, SimError, World};

/// Меньшая часть дня – ошибка округления, работать человеку некогда.
const MIN_TIME: f64 = 1e-9;

/// Фирма одного владельца. Полка, цена, качество и известность – его собственные.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Firm {
    pub opened_on: u32,
    /// Ставка: деньги в день за единицу силы.
    pub wage: f64,
    pub workers: Vec<u32>,
    /// С какого дня открыта вакансия.
    pub vacancy: Option<u32>,
    /// Кто хочет на это место и сколько всего приходило за месяц.
    pub applicants: Vec<u32>,
    pub seekers: u32,
    /// Не выплаченное тем, кто уже ушёл.
    pub debts: Vec<Debt>,
    /// Деньги, отложенные на новое место. Зарплатный запас их не касается: сильному работнику платят больше, чем
    /// обычному, на которого рассчитывали, и без этого его место осталось бы пустым.
    pub place_fund: Money,
    /// Сколько машин обещано новому месту.
    pub place_machines: u32,
    /// Копит ли фирма на место для ещё одного работника.
    pub is_growing: bool,
    /// Сколько месяцев подряд работники не окупаются и сколько владелец получает меньше, чем получал бы один.
    pub bad_months: u32,
    pub poor_months: u32,
    pub most_workers: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Debt {
    pub worker: u32,
    pub amount: Money,
}

/// Имущество разорившейся фирмы: сколько товара на полке ещё принадлежит ей и кому она должна.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Estate {
    pub since: u32,
    pub goods: [Qty; Good::COUNT],
    pub debts: Vec<Debt>,
}

/// Почему фирмы не стало.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClosureReason {
    /// Нечем платить работникам.
    Bankrupt,
    /// Владелец полгода получал меньше, чем получал бы один.
    Unprofitable,
    /// Работники разошлись или уволены, новые не нужны.
    Deserted,
    /// За всё время никого не наняли.
    NeverHired,
}

impl ClosureReason {
    pub const ALL: [Self; 4] = [Self::Bankrupt, Self::Unprofitable, Self::Deserted, Self::NeverHired];

    pub fn key(self) -> &'static str {
        match self {
            Self::Bankrupt => "bankrupt",
            Self::Unprofitable => "unprofitable",
            Self::Deserted => "deserted",
            Self::NeverHired => "never_hired",
        }
    }
}

/// Закрытая фирма. Нужна только для отчётов.
#[derive(Clone, Copy, Debug)]
pub struct Closure {
    pub owner: usize,
    pub good: Good,
    pub days: u32,
    /// Сколько работников было в лучшее время.
    pub most_workers: u32,
    pub reason: ClosureReason,
    /// Сколько осталась должна работникам.
    pub debt: Money,
}

/// Наём. Нужен только для отчётов.
#[derive(Clone, Copy, Debug)]
pub struct Hire {
    pub owner: usize,
    pub worker: usize,
    /// Нанимал ли владелец в эту фирму раньше.
    pub is_first: bool,
}

/// Почему работник ушёл из фирмы.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DepartureReason {
    /// Уволен: товар залежался.
    Stale,
    /// Уволен: работники давно не окупаются.
    Loss,
    /// Фирма закрылась.
    Closed,
    /// Ушёл сам: в своё дело или в другую фирму.
    OwnBusiness,
    OtherFirm,
}

impl DepartureReason {
    pub const ALL: [Self; 5] = [Self::Stale, Self::Loss, Self::Closed, Self::OwnBusiness, Self::OtherFirm];

    pub fn key(self) -> &'static str {
        match self {
            Self::Stale => "stale",
            Self::Loss => "loss",
            Self::Closed => "closed",
            Self::OwnBusiness => "own_business",
            Self::OtherFirm => "other_firm",
        }
    }
}

/// Уход работника. Нужен только для отчётов.
#[derive(Clone, Copy, Debug)]
pub struct Departure {
    pub owner: usize,
    pub worker: usize,
    pub reason: DepartureReason,
}

/// Что видно о фирме снаружи. Деньги – за день.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct FirmView {
    pub workers: u32,
    /// Ставка за единицу силы.
    pub wage: f64,
    /// Деньги на счёте фирмы.
    pub money: Money,
    pub has_vacancy: bool,
    /// Сколько приносят работники и сколько получают.
    pub contribution: f64,
    pub payroll: f64,
    /// Продажи дела за день, недавние и за `firms.steady_days`, и сколько оно может сделать.
    pub sales: f64,
    pub steady_sales: f64,
    pub output: f64,
    /// Во сколько раз больше успевает сегодня каждый, чем успел бы один.
    pub speedup: f64,
    pub days: u32,
}

/// Место, которое фирма готова купить обычному новичку. Деньги – за день, кроме цены места.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NewPlace {
    pub tools: f64,
    pub machines: u32,
    pub cost: f64,
    pub revenue: f64,
    pub contribution: f64,
    /// Принесёт ли новичок заметно больше, чем получит.
    pub pays_off: bool,
}

/// Кто с кем работает.
impl World {
    pub fn employer(&self, bot: usize) -> Option<usize> {
        self.bots.employer[bot].map(|owner| owner as usize)
    }

    /// Ищет ли работу уволенный, у которого своего дела нет.
    pub fn is_jobless(&self, bot: usize) -> bool {
        self.bots.jobless[bot]
    }

    pub(crate) fn works_for_self(&self, bot: usize) -> bool {
        self.bots.employer[bot].is_none() && !self.bots.jobless[bot]
    }

    /// На чью полку идёт сделанное: на полку владельца фирмы или на свою.
    pub(crate) fn master_of(&self, bot: usize) -> usize {
        self.employer(bot).unwrap_or(bot)
    }

    pub(crate) fn has_firm(&self, bot: usize) -> bool {
        self.bots.firm[bot].is_some()
    }

    pub(crate) fn firm(&mut self, owner: usize) -> &mut Firm {
        self.bots.firm[owner].as_mut().expect("у бота есть фирма")
    }

    /// Товар, который бот делает в своём деле.
    pub(crate) fn own_trade(&self, bot: usize) -> Option<Good> {
        self.works_for_self(bot).then(|| self.bots.profession[bot])
    }

    pub(crate) fn staff(&self, owner: usize) -> &[u32] {
        self.bots.firm[owner].as_ref().map_or(&[], |firm| &firm.workers)
    }

    /// Владелец и его работники. У мастера без фирмы – он один.
    pub(crate) fn team(&self, owner: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::once(owner).chain(self.staff(owner).iter().map(|&worker| worker as usize))
    }

    /// Дорога работника на фирму, в долях дня.
    pub(crate) fn commute(&self, worker: usize, owner: usize) -> f64 {
        if !self.config.switches.distance {
            return 0.0;
        }
        self.road_between(self.home_village(worker), self.home_village(owner))
    }

    /// Какую часть дня бот работает руками: у работника часть уходит на дорогу, у владельца – на работников.
    pub(crate) fn hands_time(&self, bot: usize) -> f64 {
        match self.employer(bot) {
            // Бывший торговец сначала возвращается домой.
            Some(_) if self.buys_on_the_spot(bot) || self.is_on_road(bot) => 0.0,
            Some(owner) => (1.0 - self.commute(bot, owner)).max(0.0),
            None => self.owner_time(self.staff(bot).len()),
        }
    }

    /// Сколько времени остаётся владельцу, если у него столько работников.
    fn owner_time(&self, workers: usize) -> f64 {
        (1.0 - self.config.firms.manage_days * workers as f64).max(0.0)
    }

    /// Талант и опыт в профессии: за них фирма и платит.
    pub(crate) fn craft(&self, good: Good, bot: usize) -> f64 {
        self.bots.talent[good as usize][bot] * self.skill_factor(good, bot)
    }

    /// Сколько работник зарабатывает за здоровый день. Дорога не оплачена.
    pub fn daily_wage(&self, worker: usize) -> f64 {
        self.bots.wage[worker] * self.craft(self.bots.profession[worker], worker) * self.hands_time(worker)
    }

    pub(crate) fn payroll(&self, owner: usize) -> f64 {
        self.staff(owner).iter().map(|&worker| self.daily_wage(worker as usize)).sum()
    }

    /// Выпуск всего дела за полный день, если все сыты и здоровы.
    pub(crate) fn business_output(&self, owner: usize) -> f64 {
        if !self.has_firm(owner) {
            return self.full_output(owner);
        }
        self.own_outputs(owner) * self.usual_speedup(owner)
    }

    /// То же без выигрыша от разделения труда: сколько все сделали бы поодиночке.
    fn own_outputs(&self, owner: usize) -> f64 {
        self.team(owner).map(|bot| self.full_output(bot) * self.labor_factor(bot, self.hands_time(bot))).sum()
    }

    /// Сколько дело может продать за день, с поправкой на голод и болезни.
    pub(crate) fn business_capacity(&self, owner: usize) -> f64 {
        if !self.has_firm(owner) {
            return self.full_output(owner) * self.health(owner);
        }
        let output =
            |bot| self.full_output(bot) * self.health(bot) * self.labor_factor(bot, self.hands_time(bot));
        self.team(owner).map(output).sum::<f64>() * self.speedup(owner)
    }

    /// Какую часть товара делает бот. У мастера без фирмы – весь.
    pub(crate) fn share_of_output(&self, bot: usize) -> f64 {
        let owner = self.master_of(bot);
        if !self.has_firm(owner) {
            return 1.0;
        }
        let own = self.full_output(bot) * self.labor_factor(bot, self.hands_time(bot));
        let all = self.own_outputs(owner);
        if all > 0.0 { own / all } else { 0.0 }
    }

    /// Сила всего дела: с ней сравнивают его доход. Выигрыш от разделения труда – тоже его часть: новичку, который
    /// начнёт один, он не достанется.
    pub(crate) fn business_strength(&self, owner: usize) -> f64 {
        let strength: f64 = self.team(owner).map(|bot| self.strength(self.bots.profession[bot], bot)).sum();
        strength * self.usual_speedup(owner)
    }

    pub fn firm_view(&self, owner: usize) -> Option<FirmView> {
        let firm = self.bots.firm[owner].as_ref()?;
        Some(FirmView {
            workers: firm.workers.len() as u32,
            wage: firm.wage,
            money: self.firm_money(owner),
            has_vacancy: firm.vacancy.is_some(),
            contribution: self.staff_contribution(owner),
            payroll: self.payroll(owner),
            sales: self.bots.sales[owner],
            steady_sales: self.bots.steady_sales[owner],
            output: self.business_output(owner),
            speedup: self.speedup(owner),
            days: self.day - firm.opened_on,
        })
    }

    /// Фирмы, которых сегодня не стало.
    pub fn closures(&self) -> &[Closure] {
        &self.closures
    }

    /// Кого сегодня наняли.
    pub fn hires(&self) -> &[Hire] {
        &self.hires
    }

    /// Кто сегодня ушёл из фирм.
    pub fn departures(&self) -> &[Departure] {
        &self.departures
    }

    pub(crate) fn note_departure(&mut self, worker: usize, reason: DepartureReason) {
        if let Some(owner) = self.employer(worker) {
            self.departures.push(Departure { owner, worker, reason });
        }
    }
}

/// Разделение труда.
impl World {
    /// Во сколько раз больше успевает каждый, когда вместе работают столько человек.
    pub(crate) fn speedup_of(&self, good: Good, people: usize) -> f64 {
        let gain = *self.config.division.get(good);
        if !self.config.switches.division || people < 2 || gain == 0.0 {
            return 1.0;
        }
        pow(people as f64, gain)
    }

    /// Есть ли боту где и когда работать: на месте лежат инструменты, и не весь день уходит на дорогу
    /// или на работников.
    fn has_place(&self, bot: usize) -> bool {
        self.goods.own(Good::Tools, bot) > 0 && self.hands_time(bot) > MIN_TIME
    }

    fn is_healthy(&self, bot: usize) -> bool {
        self.bots.illness[bot] == 0.0
    }

    /// То же, когда все здоровы: по этому считают обычный выпуск.
    fn usual_speedup(&self, owner: usize) -> f64 {
        if self.staff(owner).is_empty() {
            return 1.0;
        }
        let people = self.team(owner).filter(|&bot| self.has_place(bot)).count();
        self.speedup_of(self.bots.profession[owner], people)
    }

    /// Во сколько раз больше успевает сегодня каждый в деле. Больные и те, у кого место ещё пустое, не в счёт.
    pub(crate) fn speedup(&self, owner: usize) -> f64 {
        if self.staff(owner).is_empty() {
            return 1.0;
        }
        let people = self.team(owner).filter(|&bot| self.is_healthy(bot) && self.has_place(bot)).count();
        self.speedup_of(self.bots.profession[owner], people)
    }

    /// То же для расчёта, окупятся ли инструменты этого бота: с ними место уже не будет пустым.
    pub(crate) fn speedup_with_tools(&self, bot: usize) -> f64 {
        let owner = self.master_of(bot);
        if self.staff(owner).is_empty() {
            return 1.0;
        }
        let works = |&person: &usize| {
            let is_equipped = person == bot || self.goods.own(Good::Tools, person) > 0;
            is_equipped && self.is_healthy(person) && self.hands_time(person) > MIN_TIME
        };
        self.speedup_of(self.bots.profession[owner], self.team(owner).filter(works).count())
    }
}

/// Счёт фирмы.
impl World {
    /// Деньги на счёте фирмы. Без фирмы там пусто, если за ботом не числится долгов.
    pub(crate) fn firm_money(&self, owner: usize) -> Money {
        self.bots.firm_account.get(owner).map_or(0, |account| self.ledger.balances()[account.0 as usize])
    }

    /// Все деньги бота: и личные, и на счёте его фирмы.
    pub fn wealth(&self, bot: usize) -> Money {
        self.money(bot) + self.firm_money(bot)
    }

    /// С какого счёта бот покупает: инструменты фирмы – с её счёта, остальное – со своего.
    pub(crate) fn purse(&self, buyer: usize, good: Good) -> AccountId {
        if good == Good::Tools && self.has_firm(buyer) {
            return self.bots.firm_account[buyer];
        }
        self.bots.accounts[buyer]
    }

    /// Выручка. Дело фирмы приносит деньги на её счёт, имущество разорившейся – на погашение её долгов,
    /// а остатки прежней профессии – самому владельцу.
    pub(crate) fn receive(
        &mut self,
        from: AccountId,
        seller: usize,
        good: Good,
        qty: Qty,
        cost: Money,
    ) -> Result<(), SimError> {
        let own = self.bots.accounts[seller];
        let mut left = cost;
        if let Some(estate) = &mut self.bots.estate[seller] {
            let owed = &mut estate.goods[good as usize];
            let part = qty.min(*owed);
            if part > 0 {
                *owed -= part;
                let share = (cost as f64 * (part as f64 / qty as f64)) as Money;
                self.ledger.transfer(from, self.bots.firm_account[seller], share)?;
                left -= share;
            }
        }
        let is_business = self.has_firm(seller) && self.bots.profession[seller] == good;
        if is_business {
            self.month.firm_revenue += left as f64;
        }
        Ok(self.ledger.transfer(
            from,
            if is_business { self.bots.firm_account[seller] } else { own },
            left,
        )?)
    }

    /// Владелец вкладывает в фирму личные деньги. Отложенного на покупки не может быть больше, чем осталось.
    pub(crate) fn invest(&mut self, owner: usize, amount: Money) -> Result<(), SimError> {
        self.ledger.transfer(self.bots.accounts[owner], self.bots.firm_account[owner], amount)?;
        let left = self.money(owner);
        let savings = &mut self.bots.need_savings[owner];
        savings.amount = savings.amount.min(left);
        Ok(())
    }

    /// Больше этого владелец в фирму за раз не вложит.
    pub(crate) fn largest_stake(&self, owner: usize) -> f64 {
        self.money(owner) as f64 * self.bots.risk[owner]
    }

    /// Сколько фирма должна уже сейчас.
    pub(crate) fn wages_due(&self, owner: usize) -> Money {
        let due: Money = self.staff(owner).iter().map(|&worker| self.bots.wage_due[worker as usize]).sum();
        let firm = self.bots.firm[owner].as_ref();
        due + firm.map_or(0, |firm| firm.debts.iter().map(|debt| debt.amount).sum())
    }

    /// Деньги сверх долгов и запаса на зарплаты, в том числе тому, кого фирма сейчас ищет.
    pub(crate) fn free_money(&self, owner: usize) -> f64 {
        let firm = self.bots.firm[owner].as_ref().expect("у бота есть фирма");
        let newcomer = if firm.vacancy.is_some() { firm.wage * self.config.talent.mean } else { 0.0 };
        let reserve = self.config.firms.start_wages * (self.payroll(owner) + newcomer);
        self.firm_money(owner) as f64 - reserve - self.wages_due(owner) as f64
    }
}

/// Рабочие места.
impl World {
    /// Доля возможного выпуска, которую фирма продаёт. Пока продаж не было – весь.
    pub(crate) fn sold_share(&self, owner: usize) -> f64 {
        let (sales, capacity) = (self.bots.sales[owner], self.bots.capacity[owner]);
        if capacity > 0.0 { (sales / capacity).min(1.0) } else { 1.0 }
    }

    /// Та же доля для решения о найме: меньшая из нынешней и той, что вышла бы при продажах за `steady_days`.
    pub(crate) fn steady_share(&self, owner: usize) -> f64 {
        let output = self.business_output(owner);
        if !self.config.switches.steady_hiring || output <= 0.0 {
            return self.sold_share(owner);
        }
        self.sold_share(owner).min(self.bots.steady_sales[owner] / output)
    }

    /// Сколько приносит за день дело, где остались только эти работники: проданное из сделанного по нынешней цене
    /// минус износ. Долю проданного берут нынешнюю, больных считают здоровыми.
    fn crew_worth(&self, owner: usize, stays: impl Fn(usize) -> bool) -> f64 {
        let workers = self.staff(owner).iter().filter(|&&worker| stays(worker as usize)).count();
        let share = self.sold_share(owner);
        let (mut people, mut output, mut wear) = (0, 0.0, 0.0);
        for bot in self.team(owner).filter(|&bot| bot == owner || stays(bot)) {
            let time = if bot == owner { self.owner_time(workers) } else { self.hands_time(bot) };
            people += usize::from(time > MIN_TIME && self.goods.own(Good::Tools, bot) > 0);
            output += self.full_output(bot) * self.labor_factor(bot, time);
            wear += self.wear_cost(bot, time * share);
        }
        let speedup = self.speedup_of(self.bots.profession[owner], people);
        output * speedup * share * self.making_price(owner) - wear
    }

    /// Сколько за день приносят все работники вместе: дело с ними минус то, что владелец сделал бы один. Больше
    /// этого платить нельзя. Без разделения труда – просто сумма вкладов.
    pub(crate) fn staff_contribution(&self, owner: usize) -> f64 {
        if !self.config.switches.division {
            return self.staff(owner).iter().map(|&worker| self.contribution(worker as usize)).sum();
        }
        if self.staff(owner).is_empty() {
            return 0.0;
        }
        self.crew_worth(owner, |_| true) - self.crew_worth(owner, |_| false)
    }

    /// Сколько за день приносит один работник. С разделением труда – дело с ним минус дело без него: он ускоряет
    /// и остальных, поэтому сумма таких вкладов больше общего. Без него – только то, что он сделал сам.
    pub(crate) fn contribution(&self, worker: usize) -> f64 {
        let owner = self.master_of(worker);
        if self.config.switches.division {
            return self.crew_worth(owner, |_| true) - self.crew_worth(owner, |other| other != worker);
        }
        let (time, share) = (self.hands_time(worker), self.sold_share(owner));
        let output = self.full_output(worker) * self.labor_factor(worker, time);
        output * share * self.making_price(owner) - self.wear_cost(worker, time * share)
    }

    /// Новое место для обычного новичка. Инструментов – сколько окупится, как и для себя. Машин – сколько нужно,
    /// чтобы работник окупился, но только те, что окупятся сами. Свободное место на складе берут как есть.
    /// `share` – какую долю сделанного удастся продать.
    pub(crate) fn new_place(&self, owner: usize, wage: f64, share: f64) -> NewPlace {
        self.place_for(owner, self.config.talent.mean, wage, share)
    }

    /// То же для новичка такой силы.
    pub(crate) fn place_for(&self, owner: usize, strength: f64, wage: f64, share: f64) -> NewPlace {
        let (production, machines) = (&self.config.production, &self.config.machines);
        let price = self.local_price(Good::Tools, owner);
        // С инструментами новичок – ещё один человек в деле.
        let bare = self.bare_revenue(owner, strength, share) * self.speedup_after_hire(owner, true);
        let exponent = production.capital_exponent;
        let place = |tools: f64, count: u32, cost: f64| {
            let place = self.place_with(owner, strength, wage, share, (tools, count));
            NewPlace { cost, ..place }
        };
        if let Some(ready) = self.goods.best_place(owner) {
            return place(to_units(ready.tools), self.assembled_from(ready.installed).0, 0.0);
        }
        let limit = if self.config.switches.machines && self.config.switches.place_machines {
            machines.max
        } else {
            0
        };
        let (mut best, mut built) = (NewPlace::default(), 0.0);
        for count in 0..=limit {
            let gained: f64 = (0..count).map(|_| machines.gain).product();
            let gain = exponent * bare * gained * self.config.market.tool_payback_days / price;
            let tools = (pow(gain, 1.0 / (1.0 - exponent)) - production.bare_hands).max(0.0).floor();
            if count > 0 {
                let kit = to_units(self.machine_cost(count - 1)) * price;
                let gain = best.revenue * (machines.gain - 1.0) - self.repair(count - 1) * price;
                if gain * machines.payback_days < kit {
                    break;
                }
                built += kit;
            }
            best = place(tools, count, tools * price + built);
            if best.pays_off {
                break;
            }
        }
        best
    }

    /// Во сколько раз больше станет успевать каждый, когда придёт ещё один работник.
    fn speedup_after_hire(&self, owner: usize, is_equipped: bool) -> f64 {
        let people = self.team(owner).filter(|&bot| self.has_place(bot)).count();
        self.speedup_of(self.bots.profession[owner], people + usize::from(is_equipped))
    }

    /// На сколько за день больше принесут остальные, когда придёт ещё один работник: все ускорятся, но владельцу
    /// останется меньше времени.
    fn gain_of_others(&self, owner: usize, share: f64, is_equipped: bool) -> f64 {
        if !self.config.switches.division {
            return 0.0;
        }
        let workers = self.staff(owner).len();
        let (now, later) = (self.owner_time(workers), self.owner_time(workers + 1));
        let own = |time: f64| self.full_output(owner) * self.labor_factor(owner, time);
        let staff: f64 = self
            .staff(owner)
            .iter()
            .map(|&worker| worker as usize)
            .map(|worker| self.full_output(worker) * self.labor_factor(worker, self.hands_time(worker)))
            .sum();
        let after = (staff + own(later)) * self.speedup_after_hire(owner, is_equipped);
        let before = (staff + own(now)) * self.usual_speedup(owner);
        let saved = self.wear_cost(owner, now * share) - self.wear_cost(owner, later * share);
        (after - before) * share * self.making_price(owner) + saved
    }

    /// Выручка за день от новичка с пустыми руками, без помощи остальных.
    fn bare_revenue(&self, owner: usize, strength: f64, share: f64) -> f64 {
        let good = self.bots.profession[owner];
        let output = self.config.goods.get(good).output * strength;
        output * self.land_factor(good, owner) / self.bots.quality[owner] * self.making_price(owner) * share
    }

    /// Что даст новичок на месте, где уже есть столько инструментов и машин.
    pub(crate) fn place_with(
        &self,
        owner: usize,
        strength: f64,
        wage: f64,
        share: f64,
        (tools, count): (f64, u32),
    ) -> NewPlace {
        let production = &self.config.production;
        let gained: f64 = (0..count).map(|_| self.config.machines.gain).product();
        let repair: f64 = (0..count).map(|number| self.repair(number)).sum();
        let wear = if self.config.switches.tool_wear { production.tool_wear } else { 0.0 };
        let made = pow(production.bare_hands + tools, production.capital_exponent);
        let is_equipped = tools > 0.0;
        let speedup = self.speedup_after_hire(owner, is_equipped);
        let revenue = self.bare_revenue(owner, strength, share) * speedup * gained * made;
        let price = self.local_price(Good::Tools, owner);
        let contribution = revenue - (tools * wear + repair) * share * price
            + self.gain_of_others(owner, share, is_equipped);
        let enough = wage * strength * (1.0 + self.config.career.min_gain);
        NewPlace { tools, machines: count, cost: 0.0, revenue, contribution, pays_off: contribution > enough }
    }

    /// Инструменты на машины, которые фирма решила поставить на место работника, и ещё не купила.
    pub(crate) fn missing_for_place(&self, worker: usize) -> Qty {
        let promised: Qty = (0..self.bots.promised_machines[worker]).map(|n| self.machine_cost(n)).sum();
        (promised - self.goods.installed(worker)).max(self.missing_for_machine(worker))
    }

    /// Фирма покупает инструменты на все места: сначала рабочие, потом на машины – где окупятся быстрее.
    /// Своему месту владелец покупает так же, как остальным.
    pub(crate) fn equip_firm(
        &mut self,
        owner: usize,
        fair: &mut Fair,
        rng: &mut Rng,
    ) -> Result<(), SimError> {
        let fund = self.firm(owner).place_fund;
        let spare = self.firm_money(owner) - self.wages_due(owner);
        let free = self.free_money(owner).max(fund.min(spare) as f64);
        let good = Good::Tools;
        let cheapest = self.cheapest_tools(owner, fair);
        if free < cheapest.min(self.local_price(good, owner)) {
            return Ok(());
        }
        let needs = |bot| self.missing_for_machine(bot) > 0 || self.profitable_tools(bot, cheapest) >= UNIT;
        if !self.team(owner).any(needs) {
            return Ok(());
        }
        let price = self.find_offers(good, owner, fair, rng);
        let working = self
            .team(owner)
            .map(|bot| (bot, self.whole_lots(good, self.profitable_tools(bot, price)), false));
        let working: Vec<(usize, Qty, bool)> = working.filter(|wish| wish.1 > 0).collect();
        let mut machines: Vec<(f64, usize)> = self
            .team(owner)
            .filter(|&bot| self.missing_for_machine(bot) > 0)
            .map(|bot| (self.machine_payback(bot, price), bot))
            .collect();
        machines.sort_by(|a, b| a.0.total_cmp(&b.0));
        let machines = machines.into_iter().map(|(_, bot)| (bot, self.missing_for_machine(bot), true));
        let wishes: Vec<(usize, Qty, bool)> = working.into_iter().chain(machines).collect();
        let mut money = free as Money;
        for (bot, wanted, is_machine) in wishes {
            let taken = self.take_own_tools(owner, wanted, fair)?;
            let before = self.goods.own(good, owner);
            let cost = self.buy(good, owner, wanted - taken, money, fair, None)?;
            money -= cost;
            let firm = self.firm(owner);
            firm.place_fund = (firm.place_fund - cost).max(0);
            let got = taken + self.goods.own(good, owner) - before;
            if bot != owner {
                self.goods.equip(owner, bot, got)?;
            }
            if is_machine {
                self.goods.install(bot, got)?;
            }
            if got < wanted {
                break;
            }
        }
        Ok(())
    }

    /// Мастер по инструментам берёт их для фирмы с собственной полки. Это тоже доход, по рыночной цене.
    fn take_own_tools(&mut self, owner: usize, wanted: Qty, fair: &Fair) -> Result<Qty, SimError> {
        let good = Good::Tools;
        if self.bots.profession[owner] != good {
            return Ok(0);
        }
        let qty = self.whole_lots(good, wanted.min(self.own_shelf(good, owner)));
        if qty == 0 {
            return Ok(0);
        }
        let value = to_units(qty) * self.local_price(good, owner);
        self.goods.hand_over(good, owner, owner, qty)?;
        fair.note_sold_out(good, !self.has_goods(good, owner));
        self.bots.price_search[owner].record_own_use(qty);
        self.bots.taken_today[owner] += qty;
        self.bots.income_today[owner] += value;
        self.note_own_use(good, owner, qty, value);
        Ok(qty)
    }

    /// Стоит ли ехать за инструментом: хотя бы на одно место он нужен.
    pub(crate) fn is_tool_worth_to_team(&self, owner: usize, price: f64) -> bool {
        self.team(owner).any(|bot| self.is_tool_worth(bot, price))
    }
}

/// Рабочий день.
impl World {
    /// Работники и безработные ничего не делают сами: день работника считается вместе с фирмой.
    pub(crate) fn start_workers_day(&mut self) {
        for bot in 0..self.bots.len() {
            if !self.works_for_self(bot) {
                self.bots.labor[bot] = 0.0;
                self.bots.income_today[bot] = 0.0;
                (self.bots.made_today[bot], self.bots.taken_today[bot]) = (0, 0);
            }
        }
    }

    /// Все работают столько, сколько позволяет место на полке. Сделанное ложится на полку владельца. Зарплата
    /// идёт за время на работе, даже если склад полон: простой – риск фирмы, а не работника.
    pub(crate) fn work_in_firm(&mut self, owner: usize) -> Result<(), SimError> {
        let good = self.bots.profession[owner];
        let load = self.labor(owner, self.business_output(owner));
        let mut team = Vec::with_capacity(self.staff(owner).len() + 1);
        let mut people = 0;
        for bot in self.team(owner).collect::<Vec<_>>() {
            // Вчерашняя дорога за покупками отнимает время и у работы.
            let lost = 1.0 - self.time_after_road(bot);
            let time = (self.hands_time(bot) - lost).max(0.0);
            people += usize::from(time > MIN_TIME && self.is_healthy(bot) && self.has_place(bot));
            team.push((bot, time));
        }
        let speedup = self.speedup_of(good, people);
        let (mut output, mut costs) = (0.0, 0.0);
        for (bot, time) in team {
            let labor = load * time;
            self.bots.labor[bot] = labor;
            if labor > 0.0 {
                output += self.full_output(bot) * self.health(bot) * self.labor_factor(bot, labor);
            }
            if bot != owner {
                let pay = (self.bots.wage[bot] * self.craft(good, bot) * time * self.health(bot)) as Money;
                self.bots.wage_due[bot] += pay;
                self.bots.income_today[bot] = pay as f64;
                costs += pay as f64;
                self.month.wages += pay as f64;
            }
            if !good.is_hired() && labor > 0.0 {
                costs += self.wear_cost(bot, labor);
                self.wear_tools(bot, labor)?;
            }
        }
        output *= speedup;
        self.bots.income_today[owner] = -costs;
        self.bots.taken_today[owner] = 0;
        let done = if good == Good::Phones { self.phone_progress(owner, output) } else { to_qty(output) };
        self.stock_up(good, owner, done)?;
        self.bots.made_today[owner] = done;
        Ok(())
    }

    /// Вечером видно, какую часть времени фирмы купили. Остальное время инструменты лежали.
    pub(crate) fn finish_hired_firm(&mut self, owner: usize, sold: f64) -> Result<(), SimError> {
        for bot in self.team(owner).collect::<Vec<_>>() {
            let labor = self.bots.labor[bot] * sold;
            self.bots.labor[bot] = labor;
            self.bots.income_today[owner] -= self.wear_cost(bot, labor);
            self.wear_tools(bot, labor)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{default_config, village_config};
    use crate::hiring::tests::{FIRST, OWNER, check, open, workshop, world_of};

    /// Двое на одинаковых местах делают вдвое больше, чем один, и всё лежит у владельца.
    #[test]
    fn worker_makes_goods_for_the_owner() {
        let mut world = workshop(10);
        open(&mut world, 100.0, 1_000_000);
        world.hire(FIRST, OWNER).unwrap();
        world.goods.forage(Good::Tools, OWNER, 8 * UNIT).unwrap();
        world.goods.equip(OWNER, FIRST, 8 * UNIT).unwrap();
        world.config.firms.manage_days = 0.1;
        let alone = world.full_output(2);
        let wear = world.wear_cost(FIRST, 1.0) + world.wear_cost(OWNER, 0.9);
        world.produce().unwrap();
        let time = pow(0.9, world.config.production.labor_exponent);
        let made = to_units(world.goods.shop(Good::Clothes, OWNER));
        assert!((made - alone * (1.0 + time)).abs() < 0.002, "{made}");
        assert_eq!(world.goods.shop(Good::Clothes, FIRST), 0);
        assert_eq!((world.bots.labor[OWNER], world.bots.labor[FIRST]), (0.9, 1.0));
        assert_eq!(world.bots.wage_due[FIRST], 100);
        assert_eq!(world.bots.income_today[FIRST], 100.0);
        assert!((world.bots.income_today[OWNER] + 100.0 + wear).abs() < 1.0);
        check(&world);
    }

    /// Мастерская, где на стольких местах, кроме хозяйского, лежит по восемь инструментов.
    fn divided(workers: usize, equipped: usize) -> World {
        let mut world = workshop(30);
        world.config.switches.division = true;
        open(&mut world, 100.0, 100_000_000);
        for bot in 1..=workers {
            world.hire(bot, OWNER).unwrap();
            if bot <= equipped {
                world.goods.forage(Good::Tools, OWNER, 8 * UNIT).unwrap();
                world.goods.equip(OWNER, bot, 8 * UNIT).unwrap();
            }
        }
        world
    }

    /// Сделано за день и сколько вышло бы поодиночке.
    fn day_of(mut world: World) -> (f64, f64) {
        let (capacity, wages) = (world.business_capacity(OWNER), world.wages_due(OWNER));
        let mut alone = world.clone();
        alone.config.switches.division = false;
        let made = |world: &mut World| {
            world.produce().unwrap();
            check(world);
            to_units(world.goods.shop(Good::Clothes, OWNER))
        };
        let (together, alone_made) = (made(&mut world), made(&mut alone));
        assert!((together - capacity).abs() < 0.002, "{together} и {capacity}");
        // Платят и изнашивают инструменты по времени, а не по выпуску.
        assert!(world.wages_due(OWNER) > wages);
        assert_eq!(world.wages_due(OWNER), alone.wages_due(OWNER));
        assert_eq!(world.goods.own(Good::Tools, FIRST), alone.goods.own(Good::Tools, FIRST));
        (together, alone_made)
    }

    #[test]
    fn everyone_makes_more_in_a_larger_team() {
        for (workers, expected) in [(1, 1.11), (4, 1.27), (9, 1.41), (19, 1.57)] {
            let (made, alone) = day_of(divided(workers, workers));
            assert!((made / alone - expected).abs() < 0.006, "{workers}: {}", made / alone);
        }
        let mut world = divided(0, 0);
        assert_eq!(world.business_output(OWNER), world.full_output(OWNER), "один и работает как один");
        world = divided(4, 4);
        world.config.division.clothes = 0.0;
        let (made, alone) = day_of(world);
        assert_eq!(made, alone);
    }

    #[test]
    fn sick_and_unequipped_do_not_make_others_faster() {
        let five = pow(5.0, 0.15);
        let mut world = divided(4, 4);
        world.bots.illness[FIRST] = 0.5;
        let usual = world.business_output(OWNER) / world.own_outputs(OWNER);
        assert!((usual - five).abs() < 1e-9, "обычный выпуск считают, как будто все здоровы");
        assert!((world.speedup(OWNER) - pow(4.0, 0.15)).abs() < 1e-9);
        let (made, alone) = day_of(world);
        assert!((made / alone - pow(4.0, 0.15)).abs() < 0.003);

        let world = divided(5, 4);
        assert!((world.speedup(OWNER) - five).abs() < 1e-9, "шестой ещё с пустыми руками");
        assert!(
            (world.speedup_with_tools(5) - pow(6.0, 0.15)).abs() < 1e-9,
            "а с инструментами поможет всем"
        );
        assert_eq!(world.speedup_with_tools(FIRST), world.speedup(OWNER));
        let (made, alone) = day_of(world);
        assert!((made / alone - five).abs() < 0.003);
    }

    /// Кто весь день в дороге, сегодня никому не помогает.
    #[test]
    fn worker_on_the_road_does_not_make_others_faster() {
        let mut world = divided(2, 2);
        world.bots.road_owed[FIRST] = 1.0;
        let expected = {
            let mut world = world.clone();
            world.config.switches.division = false;
            world.produce().unwrap();
            to_units(world.goods.shop(Good::Clothes, OWNER)) * pow(2.0, 0.15)
        };
        world.produce().unwrap();
        assert!((to_units(world.goods.shop(Good::Clothes, OWNER)) - expected).abs() < 0.002);
    }

    /// Двое портных и новичок на таком же месте: вклад до найма, после найма и по одному сходятся с выпуском дела.
    #[test]
    fn contributions_follow_from_the_output_of_the_team() {
        let mut world = divided(2, 2);
        world.bots.illness[FIRST] = 1.0;
        let price = world.making_price(OWNER);
        let net = |world: &World| {
            let wear: f64 = world.team(OWNER).map(|bot| world.wear_cost(bot, world.hands_time(bot))).sum();
            world.business_output(OWNER) * price - wear
        };
        let (three, all, first) = (net(&world), world.staff_contribution(OWNER), world.contribution(FIRST));
        let mut two = world.clone();
        two.dismiss(FIRST).unwrap();
        assert!((first - (three - net(&two))).abs() < 1e-6);
        two.dismiss(2).unwrap();
        let alone = net(&two);
        assert!((all - (three - alone)).abs() < 1e-6);
        assert!((alone - (two.full_output(OWNER) * price - two.wear_cost(OWNER, 1.0))).abs() < 1e-6);
        assert!(first + world.contribution(2) > all, "каждый ускоряет и других");

        // Новичок на том же месте принесёт столько, сколько от него ждали.
        let tools = to_units(world.goods.own(Good::Tools, FIRST));
        let mut two = world.clone();
        two.dismiss(FIRST).unwrap();
        let expected = two.place_with(OWNER, 1.0, 1.0, 1.0, (tools, 0)).contribution;
        assert!((first - expected).abs() < 1e-6, "{first} и {expected}");
        let bare = two.place_with(OWNER, 1.0, 1.0, 1.0, (0.0, 0));
        two.hire(FIRST, OWNER).unwrap();
        let place = two.goods.own(Good::Tools, FIRST);
        assert!(place > 0, "место от прежнего работника");
        two.goods.wear(Good::Tools, FIRST, place).unwrap();
        assert!((two.contribution(FIRST) - bare.contribution).abs() < 1e-6, "с пустыми руками не помощник");
    }

    #[test]
    fn contributions_are_the_old_ones_without_division() {
        let mut world = divided(2, 2);
        world.config.switches.division = false;
        let price = world.making_price(OWNER);
        let own = |bot: usize| world.full_output(bot) * price - world.wear_cost(bot, 1.0);
        assert!((world.contribution(FIRST) - own(FIRST)).abs() < 1e-9);
        assert!((world.staff_contribution(OWNER) - own(FIRST) - own(2)).abs() < 1e-9);
        assert_eq!(world.gain_of_others(OWNER, 1.0, true), 0.0);
    }

    /// Доли общего выпуска и сила дела учитывают выигрыш один раз.
    #[test]
    fn team_gain_is_counted_once() {
        let world = divided(3, 3);
        let shares: f64 = world.team(OWNER).map(|bot| world.share_of_output(bot)).sum();
        assert!((shares - 1.0).abs() < 1e-9);
        let mut alone = world.clone();
        alone.config.switches.division = false;
        let gain = pow(4.0, 0.15);
        for value in [World::business_output, World::business_capacity, World::business_strength] {
            assert!((value(&world, OWNER) / value(&alone, OWNER) - gain).abs() < 1e-9);
        }
        assert_eq!(world.solo_income(OWNER), alone.solo_income(OWNER), "один он успевает как раньше");
    }

    #[test]
    fn sick_and_far_workers_earn_less() {
        let mut config = village_config();
        (config.switches.firms, config.switches.land) = (true, false);
        let mut world = world_of(config, 1000, Good::Clothes);
        let far = (0..1000).find(|&bot| world.home_village(bot) == 5).unwrap();
        open(&mut world, 1000.0, 1_000_000);
        world.hire(FIRST, OWNER).unwrap();
        world.hire(far, OWNER).unwrap();
        world.bots.illness[FIRST] = 1.0;
        world.produce().unwrap();
        assert_eq!(world.bots.wage_due[FIRST], 500);
        let road = world.commute(far, OWNER);
        assert!(road > 0.0);
        assert_eq!(world.bots.wage_due[far], (1000.0 * (1.0 - road)) as Money);
        // Поездка за покупками отнимает время и у работы.
        world.bots.road_owed[far] = 0.25;
        world.produce().unwrap();
        let expected = (1000.0 * (1.0 - road - 0.25)) as Money;
        assert!((world.bots.wage_due[far] - (1000.0 * (1.0 - road)) as Money - expected).abs() <= 1);
    }

    /// Выручка от своего дела идёт на счёт фирмы, а от остатков прежнего – владельцу.
    #[test]
    fn firm_has_its_own_purse() {
        let mut world = workshop(10);
        open(&mut world, 100.0, 1000);
        let (own, buyer) = (world.money(OWNER), world.bots.accounts[5]);
        world.receive(buyer, OWNER, Good::Clothes, UNIT, 300).unwrap();
        world.receive(buyer, OWNER, Good::Food, UNIT, 50).unwrap();
        assert_eq!((world.firm_money(OWNER), world.money(OWNER)), (1300, own + 50));
        assert_eq!(world.wealth(OWNER), own + 1350);
        assert_eq!(world.purse(OWNER, Good::Tools), world.bots.firm_account[OWNER]);
        assert_eq!(world.purse(OWNER, Good::Food), world.bots.accounts[OWNER]);
    }

    /// Фирма покупает инструменты на место работника за свои деньги. Личные владелец не тратит.
    #[test]
    fn firm_equips_the_place_of_a_new_worker() {
        let mut world = workshop(3);
        const MAKER: usize = 2;
        world.bots.profession[MAKER] = Good::Tools;
        world.goods.produce(Good::Tools, MAKER, 100 * UNIT).unwrap();
        open(&mut world, 1.0, 1_000_000);
        world.firm(OWNER).place_machines = 1;
        world.hire(FIRST, OWNER).unwrap();
        world.bots.labor.fill(1.0);
        let own = world.money(OWNER);
        let mut fair = world.open_fair();
        let mut rng = world.rng(OWNER, crate::rng::Purpose::Offers);
        world.equip_firm(OWNER, &mut fair, &mut rng).unwrap();
        assert_eq!(world.machines(FIRST), 1, "машина обещана");
        assert!(world.goods.own(Good::Tools, FIRST) >= UNIT);
        assert!(world.firm_money(OWNER) < 1_000_000);
        assert_eq!(world.money(OWNER), own);
        check(&world);
        // Место остаётся фирме и достаётся следующему.
        let place = (world.goods.own(Good::Tools, FIRST), world.goods.installed(FIRST));
        world.dismiss(FIRST).unwrap();
        let ready = world.goods.best_place(OWNER).unwrap();
        assert_eq!((ready.tools, ready.installed), place);
        assert_eq!(world.goods.installed(FIRST), 0);
        world.hire(FIRST, OWNER).unwrap();
        assert_eq!((world.goods.own(Good::Tools, FIRST), world.goods.installed(FIRST)), place);
        assert!(world.goods.depot(OWNER).is_empty());
        check(&world);
    }

    /// Строитель с работниками продаёт не больше времени, чем есть у них всех вместе. Инструменты изнашивает только
    /// проданное, а платит он за всё.
    #[test]
    fn hired_builders_sell_no_more_than_their_time() {
        let mut config = default_config();
        config.switches.firms = true;
        let mut world = world_of(config, 10, Good::Housing);
        open(&mut world, 100.0, 1_000_000);
        world.hire(1, OWNER).unwrap();
        world.hire(2, OWNER).unwrap();
        world.produce().unwrap();
        let time = world.bots.made_today[OWNER];
        assert!((to_units(time) - world.business_output(OWNER)).abs() < 0.001);
        world.trade().unwrap();
        assert!(world.bots.taken_today[OWNER] <= time);
        world.bots.taken_today[OWNER] = time / 2;
        world.finish_hired_work().unwrap();
        assert!((world.bots.labor[1] - 0.5).abs() < 1e-3);
        assert_eq!(world.bots.wage_due[1], 100);
        check(&world);
    }

    /// Доход целой фирмы не обещают новичку: работники – часть силы дела.
    #[test]
    fn newcomer_does_not_expect_the_income_of_a_whole_firm() {
        let mut world = workshop(10);
        world.bots.profession[1..].fill(Good::Food);
        let good = Good::Clothes as usize;
        world.bots.income[OWNER] = 300.0;
        let solo = world.earnings()[good].unwrap();
        open(&mut world, 100.0, 1_000_000);
        world.hire(FIRST, OWNER).unwrap();
        world.bots.income[OWNER] = 300.0 * world.business_strength(OWNER) / solo.strength;
        let firm = world.earnings()[good].unwrap();
        let expected = |earnings| world.expected_income(5, Good::Clothes, earnings);
        assert!((expected(solo) - expected(firm)).abs() < 1e-9);
    }

    /// Склонность к риску – колокол вокруг среднего и с другими чертами не связана.
    #[test]
    fn risk_is_a_bell_and_independent() {
        let mut config = default_config();
        config.population = 20_000;
        let bots = World::new(config).unwrap().bots;
        let mean = bots.risk.iter().sum::<f64>() / bots.risk.len() as f64;
        assert!((mean - 0.5).abs() < 0.01, "{mean}");
        let near = |width: f64| {
            bots.risk.iter().filter(|&&risk| (risk - 0.5).abs() < width).count() as f64
                / bots.risk.len() as f64
        };
        assert!((near(0.2) - 0.683).abs() < 0.02 && (near(0.4) - 0.954).abs() < 0.02);
        for other in [&bots.ambition, &bots.resolve, &bots.envy, &bots.frugality] {
            assert!(crate::goals::correlation(&bots.risk, other).abs() < 0.03);
        }
    }
}
