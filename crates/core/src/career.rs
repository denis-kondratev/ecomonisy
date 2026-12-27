//! Смена профессии (раздел 5 описания).

use crate::budget::Savings;
use crate::firms::DepartureReason;
use crate::pricing::Earnings;
use crate::rng::Purpose;
use crate::search::PriceSearch;
use crate::{DAYS_PER_MONTH, Good, SimError, World};

impl World {
    /// Учится ли бот новой профессии. Ученик ничего не производит.
    pub fn is_training(&self, bot: usize) -> bool {
        self.bots.training_left[bot] > 0
    }

    /// Заканчивается ещё один день учёбы. После последнего бот выходит на рынок с рыночной ценой.
    pub(crate) fn continue_training(&mut self) {
        for bot in 0..self.bots.len() {
            // Вчерашний торговец доучивается, когда вернётся домой.
            let is_last_day_away =
                self.bots.training_left[bot] == 1 && self.village(bot) != self.home_village(bot);
            if self.is_training(bot) && !is_last_day_away {
                self.bots.training_left[bot] -= 1;
                if !self.is_training(bot) {
                    self.set_first_price(bot);
                }
            }
        }
    }

    fn set_first_price(&mut self, bot: usize) {
        let good = self.bots.profession[bot];
        let quality = self.goods.shop_quality(good, bot);
        self.bots.price[good as usize][bot] = self.fair_price_in(good, self.village(bot), quality);
    }

    /// Месячный день решений. Новичок сначала отработает месяц, а мастер по телефонам – несколько:
    /// до этого ему не с чем сравнивать.
    pub(crate) fn is_decision_day(&self, bot: usize) -> bool {
        if self.is_jobless(bot) {
            return self.is_review_day(bot);
        }
        let trial = match self.own_trade(bot) {
            Some(Good::Phones) => self.config.phones.income_days,
            _ => DAYS_PER_MONTH,
        };
        self.is_review_day(bot) && !self.is_training(bot) && self.bots.work_days[bot] >= trial
    }

    /// Раз в месяц, в свой день, бот решает, не сменить ли профессию, а с фирмами – не наняться ли. Владелец фирмы
    /// занят ею: чтобы уйти, её надо сначала закрыть.
    pub(crate) fn reconsider_professions(
        &mut self,
        earnings: &[Option<Earnings>; Good::COUNT],
        vacancies: &[usize],
    ) -> Result<(), SimError> {
        if !self.config.switches.career_change {
            return Ok(());
        }
        for bot in 0..self.bots.len() {
            if !self.is_decision_day(bot) || self.has_firm(bot) {
                continue;
            }
            let (profession, income) = self.best_alternative(bot, earnings);
            let certainty = self.own_business_worth(bot);
            let own = income * certainty;
            // Вакансии безработный смотрит чаще и по своему правилу.
            let job = if self.is_jobless(bot) { None } else { self.best_job(bot, vacancies) };
            let job = job.filter(|&(_, wage)| wage > own);
            let now = self.bots.income[bot] * if self.employer(bot).is_some() { 1.0 } else { certainty };
            let chance = self.change_chance(bot, now, job.map_or(own, |(_, wage)| wage));
            if self.rng(bot, Purpose::CareerChange).uniform() < chance {
                match job {
                    Some((owner, _)) => self.apply(bot, owner),
                    None => self.change_profession(bot, profession)?,
                }
            }
        }
        Ok(())
    }

    /// Бот открывает своё дело. В прежней профессии – сразу, в новой сначала учится.
    pub(crate) fn change_profession(&mut self, bot: usize, profession: Good) -> Result<(), SimError> {
        let is_known = !self.works_for_self(bot) && self.bots.profession[bot] == profession;
        self.note_departure(bot, DepartureReason::OwnBusiness);
        self.wind_up(bot)?;
        self.start_anew(bot, profession);
        if is_known {
            self.set_first_price(bot);
        } else {
            self.bots.training_left[bot] = self.config.career.training_days;
        }
        Ok(())
    }

    /// Бот оставляет прежнее дело или место в фирме.
    pub(crate) fn wind_up(&mut self, bot: usize) -> Result<(), SimError> {
        if !self.works_for_self(bot) {
            return self.leave_firm(bot);
        }
        // Начатую вещь уже не продать, бот оставляет её себе. Недоделанный телефон никому не нужен.
        let old = self.bots.profession[bot];
        let stock = self.goods.shop(old, bot);
        let unfinished = stock - self.whole_lots(old, stock);
        if old == Good::Phones {
            self.goods.lose(old, bot, unfinished)?;
            self.bots.phone_rest[bot] = 0.0;
        } else {
            self.goods.hand_over(old, bot, bot, unfinished)?;
        }
        self.dismantle_machines(bot)?;
        if old == Good::Trade {
            self.give_up_trade(bot);
        }
        Ok(())
    }

    /// В новом деле или на новом месте всё начинается с начала.
    pub(crate) fn start_anew(&mut self, bot: usize, profession: Good) {
        let bots = &mut self.bots;
        if bots.profession[bot] != profession {
            bots.career_changes[bot] += 1;
            self.record_career_change(bot);
        }
        let bots = &mut self.bots;
        bots.jobless[bot] = false;
        bots.profession[bot] = profession;
        // Кто идёт делать телефоны, тот о них знает.
        bots.phone_known[bot] |= profession == Good::Phones;
        bots.work_days[bot] = 0;
        bots.income[bot] = 0.0;
        (bots.sales[bot], bots.steady_sales[bot], bots.capacity[bot]) = (0.0, 0.0, 0.0);
        // В новом деле бота ещё никто не знает.
        bots.reach[bot] = self.config.reach.start;
        bots.price_search[bot] = PriceSearch::default();
        // Во время учёбы инструменты не нужны, а потом расчёт будет другим.
        bots.tool_savings[bot] = Savings::default();
        self.forget_work(bot);
    }

    fn best_alternative(&self, bot: usize, earnings: &[Option<Earnings>; Good::COUNT]) -> (Good, f64) {
        let best_income = earnings.iter().flatten().map(|e| e.income).fold(0.0, f64::max);
        // Если нигде ничего не зарабатывают, ориентир – стоимость дневной еды: пустая профессия
        // не должна остаться пустой навсегда.
        let food_cost = self.daily_food_cost(bot);
        let empty = Earnings {
            income: best_income.max(food_cost) * self.config.career.empty_income_factor,
            // Тех, с кем сравнивать, нет, поэтому считаем их обычными новичками.
            strength: self.config.talent.mean,
        };
        Good::ALL
            .into_iter()
            .filter(|&good| self.own_trade(bot) != Some(good) && self.is_available(good))
            .filter(|&good| self.can_afford_to_start(bot, good))
            // Там, где никто не работает, новичок ждёт высокий доход.
            .map(|good| {
                let known = self.known_earnings(bot, good, earnings).unwrap_or(empty);
                (good, self.expected_income(bot, good, known))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .expect("профессий больше одной")
    }

    /// Хватит ли боту на еду, пока он учится и делает первую вещь на продажу. Для быстрых дел это не важно:
    /// иначе нищий не смог бы уйти никуда.
    fn can_afford_to_start(&self, bot: usize, good: Good) -> bool {
        if !self.config.switches.living_reserve || !self.config.goods.get(good).whole_units {
            return true;
        }
        let days = 1.0 / self.output_in(good, bot);
        let career = &self.config.career;
        let idle = days + f64::from(career.training_days);
        days <= career.long_work_days || self.money(bot) as f64 >= idle * self.daily_food_cost(bot)
    }

    /// Вероятность перехода растёт с решимостью, выгодой, трудностями и нехваткой до желаемого дохода.
    /// Амбициозного выгода манит сильнее, скромного слабее, а от беды все бегут одинаково.
    /// Довольный бот от добра добра не ищет.
    fn change_chance(&self, bot: usize, income: f64, expected_income: f64) -> f64 {
        if self.is_content(bot) {
            return 0.0;
        }
        let career = &self.config.career;
        let gain = if expected_income <= 0.0 {
            0.0
        } else if income <= 0.0 {
            f64::INFINITY
        } else {
            expected_income / income - 1.0
        };
        if gain <= career.min_gain {
            return 0.0;
        }
        let escape = career.trouble_weight * self.trouble(bot);
        let pressure = (gain / career.full_gain + escape + career.goal_weight * self.shortfall(bot)).min(1.0);
        // Стремление к выгоде – то, что давление добавляет к бегству от беды. Черта действует уже после
        // потолка: иначе при большой выгоде, как на старте, разницы между ботами не было бы.
        let drive = career.ambition_weight * (2.0 * self.bots.ambition[bot] - 1.0);
        let push = pressure + drive * (pressure - escape);
        // Разорившемуся без покупателей терять нечего, робость его больше не держит.
        let ruined = self.config.switches.ruined_leave && self.is_ruined(bot);
        let resolve = if ruined { 1.0 } else { self.bots.resolve[bot] };
        (career.max_chance * resolve * push).min(1.0)
    }

    /// Насколько плохи дела, от 0 до 1: товар не продаётся или бот голодает.
    fn trouble(&self, bot: usize) -> f64 {
        if self.is_jobless(bot) {
            return 1.0;
        }
        if self.employer(bot).is_some() {
            return 1.0 - self.satiety(bot);
        }
        let good = self.product(bot);
        let unsold = self.bots.unsold_days[good as usize][bot];
        let stale = f64::from(unsold) / f64::from(self.stale_days(good));
        stale.min(1.0).max(1.0 - self.satiety(bot))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WorldConfig;
    use crate::config::{default_config, mixed_config};
    use crate::goods::{Goods, UNIT};
    use crate::needs::Need;

    fn world(seed: u32) -> World {
        let mut config = default_config();
        config.seed = seed;
        World::new(config).unwrap()
    }

    fn live(world: &mut World, days: u32) {
        for _ in 0..days {
            world.step().unwrap();
        }
    }

    fn working(world: &World, profession: Good) -> usize {
        (0..world.bots.len())
            .filter(|&bot| world.bots.profession[bot] == profession && !world.is_training(bot))
            .count()
    }

    #[test]
    fn emptied_profession_refills() {
        for seed in 1..4 {
            // Торговцам без сёл возить некуда.
            for lost in Good::ALL.into_iter().filter(|&good| good != Good::Trade) {
                let mut config = WorldConfig { seed, ..mixed_config() };
                config.phones.available_from = 1;
                let mut world = World::new(config).unwrap();
                live(&mut world, 60);
                let refuge = if lost == Good::Food { Good::Clothes } else { Good::Food };
                for bot in 0..world.bots.len() {
                    if world.bots.profession[bot] == lost {
                        world.bots.profession[bot] = refuge;
                    }
                }
                assert_eq!(working(&world, lost), 0);
                // Пока цена еды не выросла, прежний доход всех устраивает, а доход первых новичков считают
                // с нуля. С опытом новичок ждёт меньше мастера, поэтому возвращаются дней на 20 позже.
                live(&mut world, 180);
                assert!(working(&world, lost) > 10, "seed {seed}: {lost:?} {}", working(&world, lost));
            }
        }
    }

    /// Опустевшая профессия должна манить, даже когда нигде ничего не зарабатывают.
    #[test]
    fn empty_profession_attracts_when_nobody_earns() {
        let mut world = world(1);
        world.bots.profession.fill(Good::Food);
        for income in [0.0, -5.0] {
            world.bots.income.fill(income);
            let earnings = world.earnings();
            let (_, expected) = world.best_alternative(0, &earnings);
            assert!(expected > 0.0, "доход {income}");
            assert!(world.change_chance(0, world.bots.income[0], expected) > 0.0, "доход {income}");
        }
    }

    /// Средний талант в пустой профессии неизвестен, поэтому берётся из настроек.
    #[test]
    fn empty_profession_uses_mean_talent() {
        let mut world = world(1);
        world.config.talent.mean = 2.0;
        world.bots.profession.fill(Good::Food);
        world.bots.income.fill(1000.0);
        for good in [Good::Clothes, Good::Tools] {
            world.bots.talent[good as usize][0] = 2.0;
        }
        let (_, expected) = world.best_alternative(0, &world.earnings());
        assert!((expected - 1000.0 * world.config.career.empty_income_factor).abs() < 1e-9, "{expected}");
    }

    #[test]
    fn resolute_bots_change_more_often() {
        let (mut timid, mut resolute) = (0, 0);
        for seed in 1..4 {
            let mut world = world(seed);
            live(&mut world, 720);
            for bot in 0..world.bots.len() {
                match world.bots.resolve[bot] {
                    r if r < 0.2 => timid += world.bots.career_changes[bot],
                    r if r >= 0.8 => resolute += world.bots.career_changes[bot],
                    _ => {}
                }
            }
        }
        assert!(resolute > 2 * timid, "решительные {resolute}, нерешительные {timid}");
    }

    /// Еду первыми бросают решительные.
    #[test]
    fn first_to_leave_farming_are_resolute() {
        for seed in 1..4 {
            let mut world = world(seed);
            live(&mut world, 60);
            let movers: Vec<usize> =
                (0..world.bots.len()).filter(|&bot| world.bots.career_changes[bot] > 0).collect();
            assert!(movers.len() > 50, "seed {seed}: {}", movers.len());
            let mean = |values: &[f64], bots: &[usize]| {
                bots.iter().map(|&bot| values[bot]).sum::<f64>() / bots.len() as f64
            };
            let resolve = mean(&world.bots.resolve, &movers);
            assert!(resolve > 0.6, "seed {seed}: у первых решимость {resolve}, у всех 0,5");
        }
    }

    #[test]
    fn chance_grows_with_resolve_gain_and_trouble() {
        let mut world = world(1);
        world.bots.income[0] = 100.0;
        world.bots.resolve[0] = 0.5;
        world.bots.ambition[0] = 0.5;
        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        let threshold = 100.0 * (1.0 + world.config.career.min_gain);
        assert_eq!(world.change_chance(0, world.bots.income[0], threshold), 0.0);
        let base = world.change_chance(0, world.bots.income[0], 130.0);
        assert!(base > 0.0);
        assert!(world.change_chance(0, world.bots.income[0], 150.0) > base);

        world.bots.satisfaction[Need::Food as usize][0] = 0.0;
        assert!(world.change_chance(0, world.bots.income[0], 130.0) > base);
        assert_eq!(
            world.change_chance(0, world.bots.income[0], 110.0),
            0.0,
            "без выгоды трудности не заставят уйти"
        );

        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        world.bots.resolve[0] = 1.0;
        assert!(world.change_chance(0, world.bots.income[0], 130.0) > base);
        world.bots.income[0] = 0.0;
        assert_eq!(world.change_chance(0, world.bots.income[0], 1.0), world.config.career.max_chance);
    }

    /// Довольный от добра добра не ищет, а чем дальше до цели, тем охотнее бот уходит.
    #[test]
    fn content_bots_stay_and_shortfall_pushes() {
        let mut world = world(1);
        world.bots.resolve[0] = 1.0;
        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        world.market_price[Good::Food as usize] = 100.0;
        world.bots.income[0] = 200.0;
        let mut chance = |goal: f64| {
            world.bots.goal[0] = goal;
            world.change_chance(0, world.bots.income[0], 280.0)
        };
        assert_eq!(chance(2.0), 0.0);
        assert!(chance(2.1) > 0.0);
        assert!(chance(4.0) > chance(2.1));

        world.bots.goal[0] = 2.0;
        world.config.switches.desired_income = false;
        assert!(world.change_chance(0, world.bots.income[0], 280.0) > 0.0);
    }

    /// Бот, которому в другой профессии предлагают в `offer` раз больше.
    fn tempted(offer: f64, change: impl Fn(&mut World)) -> f64 {
        let mut world = world(1);
        world.config.career.ambition_weight = 0.5;
        world.bots.resolve[0] = 0.8;
        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        world.bots.income[0] = 100.0;
        world.bots.goal[0] = 1e6;
        change(&mut world);
        world.change_chance(0, world.bots.income[0], 100.0 * offer)
    }

    /// При малой выгоде и при огромной, когда давление уже на потолке.
    #[test]
    fn ambitious_bots_are_drawn_to_better_pay() {
        for offer in [1.3, 50.0] {
            let chance = |ambition: f64| tempted(offer, |w| w.bots.ambition[0] = ambition);
            assert!(chance(0.9) > chance(0.5) && chance(0.5) > chance(0.1), "выгода {offer}");
            assert!((chance(0.9) + chance(0.1) - 2.0 * chance(0.5)).abs() < 1e-12, "среднее не сдвигается");
        }
        assert_eq!(tempted(1.1, |w| w.bots.ambition[0] = 1.0), 0.0, "выгода слишком мала");
        let certain = tempted(50.0, |w| {
            w.bots.ambition[0] = 1.0;
            w.bots.resolve[0] = 1.0;
            w.config.career.max_chance = 1.0;
        });
        assert_eq!(certain, 1.0, "вероятность не больше единицы");
    }

    #[test]
    fn ambition_does_not_change_the_flight_from_trouble() {
        let added_by_trouble = |ambition: f64| {
            let chance = |satisfaction: f64| {
                tempted(1.3, |w| {
                    w.config.career.goal_weight = 0.0;
                    w.bots.ambition[0] = ambition;
                    w.bots.satisfaction[Need::Food as usize][0] = satisfaction;
                })
            };
            chance(0.0) - chance(1.0)
        };
        assert!(added_by_trouble(0.5) > 0.0);
        for ambition in [0.0, 1.0] {
            assert!((added_by_trouble(ambition) - added_by_trouble(0.5)).abs() < 1e-12, "{ambition}");
        }
    }

    /// С нулевой силой остаётся прежняя формула, до последнего знака и при любой амбициозности.
    #[test]
    fn zero_weight_switches_ambition_drive_off() {
        for (offer, satisfaction) in [(1.3, 1.0), (1.3, 0.2), (50.0, 0.0)] {
            for ambition in [0.0, 0.3, 1.0] {
                let chance = tempted(offer, |w| {
                    w.config.career.ambition_weight = 0.0;
                    w.bots.ambition[0] = ambition;
                    w.bots.satisfaction[Need::Food as usize][0] = satisfaction;
                });
                let mut world = world(1);
                world.bots.satisfaction[Need::Food as usize][0] = satisfaction;
                world.bots.income[0] = 100.0;
                world.bots.goal[0] = 1e6;
                let career = &world.config.career;
                let gain: f64 = 100.0 * offer / 100.0 - 1.0;
                let pressure = gain / career.full_gain
                    + career.trouble_weight * world.trouble(0)
                    + career.goal_weight * world.shortfall(0);
                assert_eq!(chance, career.max_chance * 0.8 * pressure.min(1.0));
            }
        }
    }

    /// То же в живом мире: скромные довольны чаще и поэтому меняют профессию реже амбициозных.
    #[test]
    fn modest_bots_change_less_often() {
        let (mut modest, mut ambitious) = ((0, 0), (0, 0));
        for seed in 1..4 {
            let mut world = world(seed);
            live(&mut world, 1080);
            for bot in 0..world.bots.len() {
                let group = match world.bots.ambition[bot] {
                    a if a < 0.3 => &mut modest,
                    a if a >= 0.7 => &mut ambitious,
                    _ => continue,
                };
                group.0 += world.bots.career_changes[bot];
                group.1 += 1;
            }
        }
        let rate = |group: (u32, u32)| f64::from(group.0) / f64::from(group.1);
        assert!(rate(ambitious) > 1.05 * rate(modest), "{} и {}", rate(ambitious), rate(modest));
    }

    #[test]
    fn stale_goods_count_as_trouble() {
        let mut world = world(1);
        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        let own = world.bots.profession[0] as usize;
        let stale_days = world.config.pricing.stale_days;
        assert_eq!(world.trouble(0), 0.0);
        world.bots.unsold_days[own][0] = stale_days / 2;
        assert_eq!(world.trouble(0), 0.5);
        world.bots.unsold_days[own][0] = 10 * stale_days;
        assert_eq!(world.trouble(0), 1.0);
        world.bots.unsold_days[own][0] = 0;
        world.bots.unsold_days[(own + 1) % Good::COUNT][0] = stale_days;
        assert_eq!(world.trouble(0), 0.0, "остатки прошлой профессии – не беда");
    }

    /// Каждый решает в свой день и только отработав месяц, в том числе после учёбы.
    #[test]
    fn decisions_are_spread_over_the_month_after_a_month_of_work() {
        let mut world = world(1);
        world.config.career.max_chance = 1.0;
        world.config.career.min_gain = 0.0;
        world.config.career.full_gain = 0.001;
        world.bots.resolve.fill(1.0);
        let mut changes_by_day = [0; DAYS_PER_MONTH as usize];
        let mut last_change = vec![0; world.bots.len()];
        let mut repeated = 0;
        for _ in 0..360 {
            let before = world.bots.career_changes.clone();
            live(&mut world, 1);
            for bot in 0..world.bots.len() {
                if world.bots.career_changes[bot] == before[bot] {
                    continue;
                }
                assert_eq!(world.day % DAYS_PER_MONTH, world.bots.review_day[bot]);
                let training = if before[bot] > 0 { world.config.career.training_days } else { 0 };
                assert!(world.day - last_change[bot] >= training + DAYS_PER_MONTH, "бот {bot}");
                repeated += usize::from(before[bot] > 0);
                last_change[bot] = world.day;
                changes_by_day[(world.day % DAYS_PER_MONTH) as usize] += 1;
            }
        }
        assert!(repeated > 0);
        assert!(changes_by_day.iter().all(|&count| count > 0), "{changes_by_day:?}");
    }

    #[test]
    fn newcomer_starts_with_the_market_price() {
        let mut world = world(1);
        let new = if world.bots.profession[0] == Good::Food { Good::Clothes } else { Good::Food };
        world.change_profession(0, new).unwrap();
        world.market_price[new as usize] = 4321.0;
        for _ in 0..world.config.career.training_days {
            assert_ne!(world.price(new, 0), 4321.0);
            world.continue_training();
        }
        assert_eq!(world.price(new, 0), 4321.0);
    }

    #[test]
    fn unfinished_work_stays_with_the_bot() {
        let mut world = world(1);
        world.bots.profession[0] = Good::Clothes;
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.goods.produce(Good::Clothes, 0, 2 * UNIT + 300).unwrap();
        world.change_profession(0, Good::Food).unwrap();
        assert_eq!(world.goods.shop(Good::Clothes, 0), 2 * UNIT);
        assert_eq!(world.goods.own(Good::Clothes, 0), 300);
    }

    #[test]
    fn training_takes_a_month_without_output() {
        let mut world = world(1);
        let new = if world.bots.profession[0] == Good::Food { Good::Clothes } else { Good::Food };
        world.change_profession(0, new).unwrap();
        for _ in 0..world.config.career.training_days {
            assert!(world.is_training(0));
            live(&mut world, 1);
            assert_eq!(world.bots.labor[0], 0.0);
            assert_eq!(world.goods.shop(new, 0), 0);
        }
        assert!(!world.is_training(0));
        live(&mut world, 1);
        assert!(world.bots.labor[0] > 0.0);
    }

    #[test]
    fn leftovers_of_old_profession_are_sold_off() {
        let mut world = world(1);
        world.config.switches.career_change = false;
        let old = world.bots.profession[0];
        let new = if old == Good::Food { Good::Clothes } else { Good::Food };
        world.goods.produce(old, 0, 2 * UNIT).unwrap();
        world.change_profession(0, new).unwrap();
        let price = world.price(old, 0);
        live(&mut world, 1);
        assert!(world.goods.shop(old, 0) == 0 || world.price(old, 0) < price);
        live(&mut world, 60);
        assert_eq!(world.goods.shop(old, 0), 0);
    }

    #[test]
    fn career_change_can_be_switched_off() {
        let mut world = world(1);
        world.config.switches.career_change = false;
        let before = world.bots.profession.clone();
        live(&mut world, 360);
        assert_eq!(world.bots.profession, before);
    }

    /// Все на рынке телефонов, а покупателей нет: бот 0 – робкий мастер без денег с готовыми телефонами.
    fn ruined_master(rule: bool) -> World {
        let mut world = world(1);
        world.config.switches.ruined_leave = rule;
        world.day = world.config.phones.available_from;
        for bot in 0..100 {
            world.bots.profession[bot] = Good::Phones;
            world.bots.work_days[bot] = 200;
            world.bots.resolve[bot] = 0.02;
            world.goods.produce(Good::Phones, bot, 2 * UNIT).unwrap();
            world.bots.unsold_days[Good::Phones as usize][bot] = world.config.phones.stale_days;
            let money = world.money(bot);
            world.ledger.transfer(world.bots.accounts[bot], world.bots.accounts[999], money - 1).unwrap();
        }
        // Телефон никому не по карману.
        world.bots.price[Good::Phones as usize].fill(1e8);
        world.market_price[Good::Phones as usize] = 1e8;
        world
    }

    /// Разорившийся без покупателей за полгода уходит, даже если робок.
    #[test]
    fn ruined_master_does_not_stay_for_years() {
        let stayed = |rule: bool| {
            let mut world = ruined_master(rule);
            live(&mut world, 180);
            (0..100).filter(|&bot| world.bots.career_changes[bot] == 0).count()
        };
        let (with_rule, without) = (stayed(true), stayed(false));
        assert!(with_rule <= 25, "с правилом остались {with_rule}");
        assert!(without >= 80, "без правила остались {without}");
    }

    /// За телефон берётся тот, кому хватит на еду до первой продажи. Быстрые дела открыты и нищему.
    #[test]
    fn long_work_needs_money_to_live_on() {
        let mut world = world(1);
        world.day = world.config.phones.available_from;
        let food = world.daily_food_cost(0);
        let days = 1.0 / world.output_in(Good::Phones, 0) + f64::from(world.config.career.training_days);
        let mut can_start = |money: f64, good: Good| {
            let extra = world.money(0) - money as i64;
            let (from, to) = if extra > 0 { (0, 1) } else { (1, 0) };
            world.ledger.transfer(world.bots.accounts[from], world.bots.accounts[to], extra.abs()).unwrap();
            world.can_afford_to_start(0, good)
        };
        assert!(!can_start(days * food * 0.9, Good::Phones) && can_start(days * food * 1.1, Good::Phones));
        assert!(Good::ALL.into_iter().filter(|&good| good != Good::Phones).all(|good| can_start(1.0, good)));
        world.config.switches.living_reserve = false;
        assert!(world.can_afford_to_start(0, Good::Phones));
    }
}
