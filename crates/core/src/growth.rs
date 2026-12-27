//! Развитие мастера: опыт, машины и охват (раздел 5 описания). Каждое правило отключается отдельно.

use crate::goods::{Qty, to_qty, to_units};
use crate::{Good, SimError, World};

/// Опыт.
impl World {
    /// День практики: в своём деле опыт растёт с трудом, в остальных понемногу забывается.
    pub(crate) fn practise(&mut self) {
        if !self.config.switches.skill {
            return;
        }
        let skill = &self.config.skill;
        let kept = 1.0 - skill.forgetting / skill.learning_days;
        for bot in 0..self.bots.len() {
            for good in Good::ALL {
                let own = &mut self.bots.skill[good as usize][bot];
                if good == self.bots.profession[bot] && !self.bots.jobless[bot] {
                    *own += (1.0 - *own) * self.bots.labor[bot] / skill.learning_days;
                } else {
                    *own *= kept;
                }
            }
        }
    }

    /// Во сколько раз опыт ускоряет работу: от 1 у новичка до `top_skill`.
    pub(crate) fn skill_factor(&self, profession: Good, bot: usize) -> f64 {
        if !self.config.switches.skill {
            return 1.0;
        }
        1.0 + (self.config.skill.top_skill - 1.0) * self.bots.skill[profession as usize][bot]
    }

    /// Во сколько раз опыт и машины увеличивают выпуск. Машины есть только в нынешней профессии.
    pub(crate) fn boost(&self, profession: Good, bot: usize) -> f64 {
        let machines = if profession == self.bots.profession[bot] { self.machine_factor(bot) } else { 1.0 };
        self.skill_factor(profession, bot) * machines
    }

    /// Сила работника, с которой сравнивают доходы: талант, опыт, машины, земля, а у артиста – талант и размер зала.
    /// В чужой профессии бот – новичок без машин и без известности.
    pub(crate) fn strength(&self, profession: Good, bot: usize) -> f64 {
        let talent = self.bots.talent[profession as usize][bot];
        if profession.uses_tools() {
            return talent * self.boost(profession, bot) * self.land_factor(profession, bot);
        }
        let known = self.config.switches.reach && profession == self.bots.profession[bot];
        talent * if known { self.bots.reach[bot] / self.config.reach.start } else { 1.0 }
    }
}

/// Машины.
impl World {
    /// Сколько инструментов уходит на машину номер `number`, считая с нуля. Каждая вдвое дороже прошлой.
    pub(crate) fn machine_cost(&self, number: u32) -> Qty {
        to_qty(self.config.machines.first_tools) << number
    }

    /// Сколько машин собрано и сколько инструментов отложено на следующую.
    fn assembled(&self, bot: usize) -> (u32, Qty) {
        self.assembled_from(self.goods.installed(bot))
    }

    pub(crate) fn assembled_from(&self, installed: Qty) -> (u32, Qty) {
        let (mut count, mut left) = (0, installed);
        if left == 0 {
            return (0, 0);
        }
        while count < self.config.machines.max && left >= self.machine_cost(count) {
            left -= self.machine_cost(count);
            count += 1;
        }
        (count, left)
    }

    pub(crate) fn machines(&self, bot: usize) -> u32 {
        self.assembled(bot).0
    }

    /// Инструменты на починку машины за полный рабочий день.
    pub(crate) fn repair(&self, number: u32) -> f64 {
        if !self.config.switches.tool_wear {
            return 0.0;
        }
        to_units(self.machine_cost(number)) * self.config.machines.wear
    }

    /// Машины, на починку которых сегодня хватает инструментов. Остальные стоят.
    fn working_machines(&self, bot: usize) -> u32 {
        let count = self.machines(bot);
        if count == 0 {
            return 0;
        }
        let mut tools = to_units(self.goods.own(Good::Tools, bot));
        (0..count)
            .find(|&number| {
                tools -= self.repair(number);
                tools < 0.0
            })
            .unwrap_or(count)
    }

    fn machine_factor(&self, bot: usize) -> f64 {
        if self.goods.installed(bot) == 0 {
            return 1.0;
        }
        (0..self.working_machines(bot)).fold(1.0, |factor, _| factor * self.config.machines.gain)
    }

    /// Инструменты на починку всех работающих машин за полный день.
    pub(crate) fn daily_repair(&self, bot: usize) -> f64 {
        (0..self.working_machines(bot)).map(|number| self.repair(number)).sum()
    }

    /// Раз в месяц, в свой день, бот решает, нужна ли ему ещё одна машина.
    pub(crate) fn review_machines(&mut self) {
        if !self.config.switches.machines {
            return;
        }
        for bot in 0..self.bots.len() {
            // О машинах работников думает владелец.
            if !self.is_jobless(bot) && self.is_decision_day(self.master_of(bot)) {
                let is_promised = self.machines(bot) < self.bots.promised_machines[bot];
                self.bots.machine_goal[bot] = is_promised || self.needs_machine(bot);
            }
        }
    }

    /// Окупится ли следующая машина. Кто и сейчас не распродаёт товар, тому она ничего не даст.
    pub(crate) fn needs_machine(&self, bot: usize) -> bool {
        let (profession, machines) = (self.bots.profession[bot], &self.config.machines);
        let (count, kit) = self.assembled(bot);
        if !profession.uses_tools()
            || count == machines.max
            || self.working_machines(bot) < count
            || !self.sells_out(bot)
        {
            return false;
        }
        let tool_price = self.local_price(Good::Tools, bot);
        let gain = self.machine_gain(bot, count, tool_price);
        gain * machines.payback_days >= to_units(self.machine_cost(count) - kit) * tool_price
    }

    /// Сколько ещё одна машина прибавит к дневному доходу.
    fn machine_gain(&self, bot: usize, count: u32, tool_price: f64) -> f64 {
        // Считаем по продажам, а не по возможному выпуску: лишнее останется на полке.
        self.daily_revenue(bot, self.config.machines.gain - 1.0) - self.repair(count) * tool_price
    }

    /// За сколько дней окупится задуманная машина.
    pub(crate) fn machine_payback(&self, bot: usize, tool_price: f64) -> f64 {
        let (count, kit) = self.assembled(bot);
        let gain = self.machine_gain(bot, count, tool_price);
        if gain > 0.0 { to_units(self.machine_cost(count) - kit) * tool_price / gain } else { f64::INFINITY }
    }

    /// Окупится ли задуманная машина, если инструменты для неё стоят столько.
    pub(crate) fn would_machine_pay(&self, bot: usize, tool_price: f64) -> bool {
        let (count, kit) = self.assembled(bot);
        self.machine_gain(bot, count, tool_price) * self.config.machines.payback_days
            >= to_units(self.machine_cost(count) - kit) * tool_price
    }

    /// Пригодится ли боту больший выпуск. У торговца – не осталось ли в прошлый раз места в повозке.
    pub(crate) fn sells_out(&self, bot: usize) -> bool {
        if self.bots.profession[bot] == Good::Trade {
            self.bots.cart[bot].was_full
        } else {
            self.sells_well(self.master_of(bot))
        }
    }

    /// Сколько денег в день принесут продажи, если вырастут на такую долю. Торговец судит по доходу: своей цены
    /// у него нет.
    pub(crate) fn daily_revenue(&self, bot: usize, growth: f64) -> f64 {
        let profession = self.bots.profession[bot];
        if profession == Good::Trade {
            self.bots.income[bot].max(0.0) * growth
        } else {
            // Машина или опыт работника увеличат только его часть общего выпуска.
            let owner = self.master_of(bot);
            self.bots.sales[owner] * growth * self.price(profession, owner) * self.share_of_output(bot)
        }
    }

    /// Сколько инструментов ещё нужно на задуманную машину.
    pub(crate) fn missing_for_machine(&self, bot: usize) -> Qty {
        if !self.config.switches.machines || !self.bots.machine_goal[bot] {
            return 0;
        }
        let (count, kit) = self.assembled(bot);
        if count == self.config.machines.max { 0 } else { self.machine_cost(count) - kit }
    }

    /// Уходя из профессии, бот разбирает машины. Отложенное на недостроенную возвращается целиком.
    pub(crate) fn dismantle_machines(&mut self, bot: usize) -> Result<(), SimError> {
        self.goods.dismantle(bot, self.salvaged(self.goods.installed(bot)))?;
        self.bots.machine_goal[bot] = false;
        Ok(())
    }

    /// Сколько инструментов останется, если разобрать такие машины.
    pub(crate) fn salvaged(&self, installed: Qty) -> Qty {
        let (_, kit) = self.assembled_from(installed);
        kit + ((installed - kit) as f64 * self.config.machines.salvage) as Qty
    }
}

/// Охват.
impl World {
    /// Разбирают ли товар: в среднем за последнее время берут не меньше обычной доли возможного выпуска.
    pub(crate) fn sells_well(&self, bot: usize) -> bool {
        let usual = self.config.pricing.search.usual_sales * self.bots.capacity[bot];
        usual > 0.0 && self.bots.sales[bot] >= usual
    }

    /// Не осталось ни одного целого места из сегодняшних.
    fn is_sold_out(&self, bot: usize) -> bool {
        let (made, taken) = (self.bots.made_today[bot], self.bots.taken_today[bot]);
        taken > 0 && self.whole_lots(self.bots.profession[bot], made - taken) == 0
    }

    /// Чей товар разбирают, о том узнают новые покупатели, остальных понемногу забывают.
    /// Опытный артист растит зал быстрее.
    pub(crate) fn spread_fame(&mut self) {
        if !self.config.switches.reach {
            return;
        }
        for bot in 0..self.bots.len() {
            if self.is_training(bot) || !self.works_for_self(bot) {
                continue;
            }
            let profession = self.bots.profession[bot];
            let is_artist = profession == Good::Shows;
            // Пока артист готовит концерт, судить не о чем. Концерт весит столько дней, сколько на него ушло.
            if is_artist && self.bots.rehearsal_days[bot] > 0 {
                continue;
            }
            let days = if is_artist { self.bots.show_every[bot] as usize } else { 1 };
            let config = &self.config.reach;
            // Полон ли зал, видно каждый вечер. Вещи берут штуками и неровно, о них судят в среднем за срок.
            let wanted = if is_artist { self.is_sold_out(bot) } else { self.sells_well(bot) };
            let change = if wanted {
                let pace = if is_artist { self.skill_factor(profession, bot) } else { 1.0 };
                1.0 + config.growth * pace
            } else {
                1.0 - config.fade
            };
            let everyone = (self.bots.len() as f64).max(config.start);
            self.bots.reach[bot] = (self.bots.reach[bot]
                * std::iter::repeat_n(change, days).product::<f64>())
            .clamp(config.start, everyone);
        }
    }

    /// Мест в самом большом зале.
    pub(crate) fn largest_hall(&self) -> f64 {
        self.masters_of(Good::Shows).into_iter().map(|bot| self.hall(bot)).fold(0.0, f64::max)
    }
}

/// Очередь продавцов, из которой известных достают чаще: шанс продавца пропорционален его охвату.
#[derive(Clone, Debug, Default)]
pub(crate) struct Crowd {
    /// Сумма охватов продавца и всех, кто стоит перед ним.
    ends: Vec<u64>,
    /// Для каждого равного отрезка билетов – продавец, с которого начинать поиск. Ушедшие только сдвигают
    /// искомое место дальше, поэтому подсказки не портятся.
    hints: Vec<u32>,
    /// Длина отрезка – `2^shift`.
    shift: u32,
    /// Сколько билетов ушло с тех пор, как расставлены подсказки.
    gone: u64,
    /// Сколько осталось тех, кого можно встретить.
    present: usize,
}

impl Crowd {
    pub fn new(weights: &[u64]) -> Self {
        let mut total = 0;
        let ends: Vec<u64> = weights
            .iter()
            .map(|weight| {
                total += weight;
                total
            })
            .collect();
        let mut crowd =
            Self { ends, present: weights.iter().filter(|&&weight| weight > 0).count(), ..Self::default() };
        crowd.place_hints();
        crowd
    }

    fn place_hints(&mut self) {
        let total = self.total();
        let buckets = (4 * self.ends.len() as u64).max(1);
        self.shift = (total / buckets).checked_ilog2().map_or(0, |log| log + 1);
        self.gone = 0;
        self.hints.clear();
        let mut place = 0;
        for start in (0..total).step_by(1 << self.shift) {
            while self.ends[place] <= start {
                place += 1;
            }
            self.hints.push(place as u32);
        }
    }

    pub fn total(&self) -> u64 {
        self.ends.last().copied().unwrap_or(0)
    }

    pub fn present(&self) -> usize {
        self.present
    }

    /// Номер того, на кого приходится `ticket` из `0..total`.
    pub fn pick(&self, ticket: u64) -> usize {
        let mut place = self.hints[(ticket >> self.shift) as usize] as usize;
        // Чаще всего продавец стоит у самой подсказки. Первые шаги делаем без ветвлений: угадать их нельзя.
        place += usize::from(self.ends[place] <= ticket);
        place += usize::from(self.ends[place] <= ticket);
        while self.ends[place] <= ticket {
            place += 1;
        }
        place
    }

    pub fn remove(&mut self, index: usize) {
        let before = if index == 0 { 0 } else { self.ends[index - 1] };
        let weight = self.ends[index] - before;
        self.ends[index..].iter_mut().for_each(|end| *end -= weight);
        self.gone += weight;
        self.present -= 1;
        // Когда ушли многие, старые подсказки указывают слишком далеко от нужного места.
        if self.gone > self.total() / 16 {
            self.place_hints();
        }
    }
}

impl World {
    /// Насколько часто встречают каждого продавца. Без правила об охвате все на виду одинаково.
    pub(crate) fn crowd(&self, sellers: &[usize], fame: &[u64]) -> Crowd {
        if !self.config.switches.reach {
            return Crowd::default();
        }
        let weights: Vec<u64> = sellers.iter().map(|&seller| fame[seller]).collect();
        Crowd::new(&weights)
    }

    /// Известность каждого бота сегодня – его охват, а у фирмы – ещё и по прилавку на каждого, кто в ней работает.
    /// Повозка приезжего бросается в глаза: его замечают не хуже,
    /// чем самого известного местного продавца того же товара, но без его прилавков. `villages` – продавцы по сёлам.
    pub(crate) fn fame(&self, villages: &[[Vec<usize>; Good::COUNT]]) -> Vec<u64> {
        let own = |bot: usize| self.bots.reach[bot].round() as u64;
        let stalls =
            |bot: usize| if self.config.switches.firm_reach { 1 + self.staff(bot).len() as u64 } else { 1 };
        let mut fame: Vec<u64> = (0..self.bots.len()).map(|bot| own(bot) * stalls(bot)).collect();
        if !self.config.switches.trader_fame {
            return fame;
        }
        for sellers in villages.iter().flat_map(|goods| Good::ALL.map(|good| (good, &goods[good as usize]))) {
            let (good, sellers) = sellers;
            let (visitors, locals): (Vec<usize>, Vec<usize>) =
                sellers.iter().partition(|&&seller| self.is_cargo(good, seller));
            let best = locals.into_iter().map(own).max().unwrap_or(0);
            for visitor in visitors {
                fame[visitor] = fame[visitor].max(best);
            }
        }
        fame
    }

    /// Инструменты сверх рабочих, купленные сегодня, идут в недостроенную машину.
    pub(crate) fn buy_machine_tools(
        &mut self,
        bot: usize,
        working: Qty,
        bought: Qty,
    ) -> Result<(), SimError> {
        let spare = (bought - working).clamp(0, self.missing_for_machine(bot));
        self.goods.install(bot, spare)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::{Goods, UNIT, basics};
    use crate::needs::Need;
    use crate::rng::{Purpose, Rng};

    const TOOLS: usize = Good::Tools as usize;

    /// Бот 0 – сытый фермер с талантом 1 и восемью инструментами, который всё распродаёт.
    fn world() -> World {
        let mut world = World::new(default_config()).unwrap();
        // Числа тестов не должны зависеть от настройки мира.
        let machines = &mut world.config.machines;
        (machines.first_tools, machines.gain, machines.max) = (10.0, 1.5, 6);
        (machines.payback_days, machines.wear, machines.salvage) = (360.0, 0.001, 0.5);
        world.config.skill.top_skill = 3.0;
        world.goods = Goods::new(world.bots.len(), basics(0, 0, 8 * UNIT));
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        for good in Good::ALL {
            world.bots.talent[good as usize][0] = 1.0;
        }
        world.market_price[TOOLS] = 100.0;
        (world.bots.sales[0], world.bots.capacity[0]) = (5.0, 5.0);
        world
    }

    /// Кладёт инструменты в машину так же, как это делает рынок.
    fn install(world: &mut World, units: i64) {
        world.goods.forage(Good::Tools, 0, units * UNIT).unwrap();
        world.goods.install(0, units * UNIT).unwrap();
    }

    #[test]
    fn skill_grows_with_work_and_fades_twice_as_slowly() {
        let mut world = world();
        let config = world.config.skill.clone();
        world.bots.labor[0] = 1.0;
        world.bots.labor[1] = 0.5;
        world.bots.skill[TOOLS][0] = 1.0;
        world.practise();
        let food = &world.bots.skill[Good::Food as usize];
        assert!((food[0] - 1.0 / config.learning_days).abs() < 1e-12);
        assert!((food[1] - food[0] / 2.0).abs() < 1e-12, "полдня работы – полдня практики");
        assert!((1.0 - world.bots.skill[TOOLS][0] - 0.5 * food[0]).abs() < 1e-12);

        for _ in 1..config.learning_days as u32 {
            world.practise();
        }
        let after = world.bots.skill[Good::Food as usize][0];
        assert!((after - 0.632).abs() < 0.001, "за срок учёбы – две трети пути: {after}");
        let idle = world.bots.skill[Good::Food as usize][2];
        assert_eq!(idle, 0.0, "без труда опыта нет");

        world.config.switches.skill = false;
        world.practise();
        assert_eq!(world.bots.skill[Good::Food as usize][0], after);
    }

    #[test]
    fn master_makes_three_times_more() {
        let mut world = world();
        let novice = world.full_output(0);
        world.bots.skill[Good::Food as usize][0] = 1.0;
        assert!((world.full_output(0) / novice - 3.0).abs() < 1e-12);
        world.config.switches.skill = false;
        assert_eq!(world.full_output(0), novice);
    }

    /// Мастера зарабатывают втрое больше новичка, и новичок это понимает. Со своим прежним опытом он ждёт больше.
    #[test]
    fn newcomer_expects_the_income_of_a_newcomer() {
        let mut world = world();
        let clothes = Good::Clothes as usize;
        for bot in 1..101 {
            world.bots.profession[bot] = Good::Clothes;
            world.bots.talent[clothes][bot] = 1.0;
            world.bots.skill[clothes][bot] = 1.0;
            world.bots.income[bot] = 300.0;
        }
        let earnings = |world: &World| world.earnings()[clothes].unwrap();
        let expected = |world: &World| world.expected_income(0, Good::Clothes, earnings(world));
        assert!((expected(&world) - 100.0).abs() < 1e-9);
        world.bots.skill[clothes][0] = 0.5;
        assert!((expected(&world) - 200.0).abs() < 1e-9);
        // Машин у новичка тоже нет.
        world.goods.forage(Good::Tools, 1, 10 * UNIT).unwrap();
        world.goods.install(1, 10 * UNIT).unwrap();
        assert!(expected(&world) < 200.0);
        world.config.switches.skill = false;
        world.config.switches.machines = false;
        world.goods.dismantle(1, 0).unwrap();
        assert!((expected(&world) - 300.0).abs() < 1e-9);
    }

    #[test]
    fn newcomer_does_not_expect_a_large_hall() {
        let mut world = world();
        for bot in 1..11 {
            world.bots.profession[bot] = Good::Shows;
            world.bots.talent[Good::Shows as usize][bot] = 1.0;
            world.bots.reach[bot] = 10.0 * world.config.reach.start;
            world.bots.income[bot] = 1000.0;
        }
        let earnings = world.earnings()[Good::Shows as usize].unwrap();
        assert!((world.expected_income(0, Good::Shows, earnings) - 100.0).abs() < 1e-9);
    }

    #[test]
    fn each_machine_costs_twice_as_much_and_multiplies_output() {
        let mut world = world();
        world.config.production.tool_wear = 0.0;
        let bare = world.full_output(0);
        install(&mut world, 9);
        assert_eq!((world.machines(0), world.full_output(0)), (0, bare), "не достроена");
        install(&mut world, 1);
        assert_eq!(world.machines(0), 1);
        assert!((world.full_output(0) / bare - 1.5).abs() < 1e-12);
        install(&mut world, 20 + 40);
        assert_eq!(world.machines(0), 3);
        assert!((world.full_output(0) / bare - 1.5 * 1.5 * 1.5).abs() < 1e-12);
        install(&mut world, 10_000);
        assert_eq!(world.machines(0), 6, "больше шести не бывает");
        // Артисту машины не помогают.
        world.bots.profession[0] = Good::Shows;
        assert!((world.full_output(0) - 20.0).abs() < 1e-12);
    }

    /// Машина работает, только если хватает инструментов на починку, и тратит их.
    #[test]
    fn machine_without_repair_stops() {
        let mut world = world();
        world.config.production.tool_wear = 0.0;
        install(&mut world, 30);
        world.produce().unwrap();
        world.goods.verify().unwrap();
        // Две машины, 30 инструментов по 0,1% за день.
        assert_eq!(world.goods.flows(Good::Tools).worn, 30);
        assert!(
            (world.bots.income_today[0] + 0.03 * world.market_price[TOOLS]).abs() < 1e-9,
            "починка – расход"
        );

        let worn_out = world.goods.own(Good::Tools, 0) - 15;
        world.goods.wear(Good::Tools, 0, worn_out).unwrap();
        assert_eq!(
            (world.machines(0), world.working_machines(0)),
            (2, 1),
            "на вторую инструментов не хватает"
        );
        world.goods.wear(Good::Tools, 0, 15).unwrap();
        assert_eq!(world.working_machines(0), 0);
        world.goods.forage(Good::Tools, 0, UNIT).unwrap();
        assert_eq!(world.working_machines(0), 2, "после починки работает снова");
    }

    #[test]
    fn machine_is_bought_only_if_it_pays_back() {
        let needs = |change: fn(&mut World)| {
            let mut world = world();
            world.bots.price[Good::Food as usize][0] = 10.0;
            change(&mut world);
            world.needs_machine(0)
        };
        // Лишние 2,5 единицы в день по 10 – это 9000 за год против 1000 за инструменты.
        assert!(needs(|_| {}));
        assert!(!needs(|w| w.bots.sales[0] = 3.0), "и так не распродаёт");
        assert!(!needs(|w| w.market_price[TOOLS] = 1000.0), "слишком дорого");
        assert!(!needs(|w| w.config.machines.payback_days = 30.0));
        assert!(!needs(|w| install(w, 630)), "все шесть уже есть");
        assert!(!needs(|w| {
            install(w, 10);
            let own = w.goods.own(Good::Tools, 0);
            w.goods.wear(Good::Tools, 0, own).unwrap();
        }));
        assert!(!needs(|w| w.bots.profession[0] = Good::Shows));
    }

    /// Инструменты для машины куплены на рынке, списаны из рабочих и сходятся при сверке.
    #[test]
    fn machine_is_assembled_from_bought_tools() {
        let mut world = world();
        // Рабочие инструменты не окупаются, поэтому всё купленное идёт в машину.
        world.config.market.tool_payback_days = 0.0;
        world.config.market.tools_share = 0.05;
        world.bots.profession[1] = Good::Tools;
        world.goods.produce(Good::Tools, 1, 100 * UNIT).unwrap();
        world.bots.price[TOOLS].fill(1000.0);
        world.bots.machine_goal[0] = true;
        let mut days = 0;
        while world.machines(0) == 0 {
            days += 1;
            world.day = days;
            let mut fair = world.open_fair();
            let mut rng = world.rng(0, Purpose::Offers);
            world.go_shopping(0, &mut fair, &mut rng).unwrap();
            world.goods.verify().unwrap();
            world.ledger.verify().unwrap();
        }
        assert!(days > 1, "за один день на машину не накопить");
        assert_eq!(world.goods.shop(Good::Tools, 1), 90 * UNIT);
        assert_eq!(world.goods.own(Good::Tools, 0), 8 * UNIT, "рабочие инструменты на месте");
    }

    #[test]
    fn changing_profession_scraps_machines() {
        let mut world = world();
        // Одна машина и 5 инструментов на следующую.
        install(&mut world, 15);
        world.change_profession(0, Good::Clothes).unwrap();
        world.goods.verify().unwrap();
        assert_eq!((world.machines(0), world.goods.installed(0)), (0, 0));
        assert_eq!(world.goods.own(Good::Tools, 0), (8 + 5 + 5) * UNIT);
        assert_eq!(world.goods.flows(Good::Tools).worn, 5 * UNIT);
    }

    /// Зал бота 0, если каждый день приходит `visitors` зрителей, а мест хватает не всем.
    fn hall_after(world: &mut World, days: u32, visitors: f64) -> f64 {
        world.bots.profession[0] = Good::Shows;
        for _ in 0..days {
            let seats = to_qty(world.full_output(0));
            world.bots.made_today[0] = seats;
            world.bots.taken_today[0] = world.whole_lots(Good::Shows, seats.min(to_qty(visitors)));
            world.spread_fame();
        }
        world.full_output(0)
    }

    /// Зал дорастает с 20 мест до всего мира, если его заполняют, а без зрителей сжимается обратно.
    #[test]
    fn hall_grows_to_the_whole_world_and_shrinks_without_demand() {
        let mut world = world();
        assert_eq!(hall_after(&mut world, 0, 0.0), 20.0);
        assert_eq!(hall_after(&mut world, 1000, 1e6), 1000.0, "больше жителей мест не бывает");
        let half = hall_after(&mut world, 280, 0.0);
        assert!(half > 400.0 && half < 600.0, "сжимается медленно: {half}");
        assert_eq!(hall_after(&mut world, 5000, 0.0), 20.0);
        // Зал останавливается там, где кончаются зрители.
        let balanced = hall_after(&mut world, 3000, 150.0);
        assert!((140.0..160.0).contains(&balanced), "{balanced}");
    }

    #[test]
    fn skilled_artist_grows_the_hall_faster() {
        let hall = |skill: f64| {
            let mut world = world();
            world.bots.skill[Good::Shows as usize][0] = skill;
            assert_eq!(world.strength(Good::Shows, 0), 1.0, "сам по себе опыт мест не добавляет");
            hall_after(&mut world, 60, 1e6)
        };
        assert!(hall(1.0) > 2.0 * hall(0.0), "{} {}", hall(1.0), hall(0.0));
    }

    #[test]
    fn fame_follows_sales() {
        let mut world = world();
        world.bots.reach.fill(100.0);
        world.bots.sales[..3].copy_from_slice(&[5.0, 3.0, 0.0]);
        world.bots.capacity[..3].copy_from_slice(&[5.0, 5.0, 0.0]);
        world.spread_fame();
        let reach = &world.bots.reach;
        assert!(reach[0] > 100.0 && reach[1] < 100.0 && reach[2] < 100.0);
        assert!(reach[0] - 100.0 > 100.0 - reach[1], "растёт быстрее, чем забывается");
        world.change_profession(0, Good::Clothes).unwrap();
        assert_eq!(world.bots.reach[0], world.config.reach.start, "в новом деле бота не знают");
    }

    /// Шанс попасть на глаза покупателю пропорционален охвату.
    #[test]
    fn known_sellers_are_met_more_often() {
        let mut crowd = Crowd::new(&[20, 0, 60, 20, 100]);
        let count = |crowd: &Crowd| {
            let mut counts = [0; 5];
            (0..crowd.total()).for_each(|ticket| counts[crowd.pick(ticket)] += 1);
            counts
        };
        assert_eq!(count(&crowd), [20, 0, 60, 20, 100]);
        crowd.remove(4);
        crowd.remove(0);
        assert_eq!(count(&crowd), [0, 0, 60, 20, 0]);

        let mut rng = Rng::new(1, 0, 0, Purpose::Offers);
        let crowd = Crowd::new(&(1..=300).collect::<Vec<_>>());
        let last_tenth =
            (0..20_000).filter(|_| crowd.pick(rng.below_u64(crowd.total())) >= 270).count() as f64;
        assert!((last_tenth / 20_000.0 - 0.19).abs() < 0.01, "{last_tenth}");
    }

    /// Мастер с опытом и машинами продаёт телефоны десятками и ищет цену по числу продаж, как все.
    #[test]
    fn strong_phone_master_works_like_a_workshop() {
        let mut world = world();
        world.bots.profession[0] = Good::Phones;
        world.goods.produce(Good::Phones, 0, 2 * UNIT).unwrap();
        world.produce().unwrap();
        assert_eq!(world.bots.labor[0], 0.0, "новичку двух готовых телефонов достаточно");

        world.bots.skill[Good::Phones as usize][0] = 1.0;
        install(&mut world, 630);
        assert!(world.full_output(0) > 0.5, "телефон меньше чем за два дня");
        world.produce().unwrap();
        assert!(world.bots.labor[0] > 0.5);
    }

    /// Пока артист готовит концерт, его не забывают. Полный концерт весит столько дней, сколько на него ушло.
    #[test]
    fn concert_counts_for_all_its_days() {
        let mut world = world();
        world.bots.profession[0] = Good::Shows;
        world.bots.reach[0] = 100.0;
        (world.bots.show_every[0], world.bots.rehearsal_days[0]) = (5, 3);
        world.spread_fame();
        assert_eq!(world.bots.reach[0], 100.0);
        world.bots.rehearsal_days[0] = 0;
        (world.bots.made_today[0], world.bots.taken_today[0]) = (50 * UNIT, 50 * UNIT);
        world.spread_fame();
        let expected = (0..5).fold(100.0, |reach, _| reach * (1.0 + world.config.reach.growth));
        assert!((world.bots.reach[0] - expected).abs() < 1e-9);
    }
}
