//! Мастер на ощупь ищет выгодное качество, а артист – ещё и частоту выступлений
//! (раздел 6 описания, «Как мастер ищет качество»).

use serde::{Deserialize, Serialize};

use crate::goods::{Qty, to_units};
use crate::pricing::MIN_PRICE;
use crate::rng::Purpose;
use crate::search::PriceSearch;
use crate::{Good, World};

/// Сколько сроков подряд ждать продаж, если их слишком мало, чтобы судить о доходе.
const MAX_PERIODS: u32 = 3;

/// Что мастер узнал о нынешнем способе работы.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct WorkTrial {
    days: u32,
    sold: Qty,
    /// Сумма дневных доходов, каждый – в долях среднего дохода работающих ботов в тот же день.
    income: f64,
    /// Как было до пробы и сколько приносило. `None` – сейчас пробы нет, мастер меряет обычный доход.
    before: Option<Before>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Before {
    quality: f64,
    show_every: u32,
    income: f64,
}

impl World {
    /// Лучшее, что умеет мастер: растёт с опытом.
    pub(crate) fn best_quality(&self, bot: usize) -> f64 {
        let config = &self.config.quality;
        let skill = self.bots.skill[self.bots.profession[bot] as usize][bot];
        config.novice + (config.max - config.novice) * skill
    }

    /// Идут ли первые дни после смены качества: по ним не судят ни о нём, ни о цене.
    pub(crate) fn is_settling(&self, bot: usize) -> bool {
        let trial = &self.bots.work_trial[bot];
        trial.before.is_some() && trial.days < self.config.quality.settle_days
    }

    /// Вечером каждый мастер записывает доход, а в конце срока решает: оставить новое или вернуть старое.
    /// Деньги дешевеют и дорожают у всех разом, поэтому доход сравнивается со средним по работающим.
    pub(crate) fn review_work(&mut self) {
        let switches = &self.config.switches;
        if !switches.quality && !switches.concerts {
            return;
        }
        let workers = (0..self.bots.len()).filter(|&bot| !self.is_training(bot) && !self.is_jobless(bot));
        let (count, sum) = workers.fold((0u32, 0.0), |(n, sum), bot| (n + 1, sum + self.bots.income[bot]));
        let usual = (sum / f64::from(count.max(1))).max(MIN_PRICE);
        for bot in 0..self.bots.len() {
            let good = self.bots.profession[bot];
            if self.is_training(bot)
                || !self.works_for_self(bot)
                || !(good.has_quality() && self.has_choice(good))
            {
                continue;
            }
            let config = &self.config.quality;
            let trial = &mut self.bots.work_trial[bot];
            trial.days += 1;
            if trial.days > config.settle_days {
                trial.income += self.bots.income_today[bot] / usual;
                trial.sold += self.bots.taken_today[bot];
            }
            let enough = to_units(trial.sold) >= self.config.pricing.search.min_sales;
            if trial.days < config.trial_days || !enough && trial.days < MAX_PERIODS * config.trial_days {
                continue;
            }
            let income = trial.income / f64::from(trial.days - config.settle_days);
            let trial = std::mem::take(trial);
            match trial.before {
                Some(before) if income < before.income => {
                    self.work_differently(bot, before.quality, before.show_every);
                }
                _ => self.try_something(bot, income),
            }
        }
    }

    fn has_choice(&self, good: Good) -> bool {
        self.config.switches.quality || good == Good::Shows
    }

    fn try_something(&mut self, bot: usize, income: f64) {
        let mut rng = self.rng(bot, Purpose::WorkTrial);
        let (kind, direction) = (rng.uniform(), rng.uniform());
        let switches = &self.config.switches;
        let (old_quality, old_every) = (self.bots.quality[bot], self.bots.show_every[bot]);
        let is_artist = self.bots.profession[bot] == Good::Shows;
        let (mut quality, mut every) = (old_quality, old_every);
        if is_artist && switches.concerts && (kind < 0.5 || !switches.quality) {
            every = if direction < 0.5 { old_every + 1 } else { old_every.saturating_sub(1) };
            every = every.clamp(1, self.config.concerts.max_days);
        } else {
            let config = &self.config.quality;
            let up = 0.5 + config.ambition_weight * (self.bots.ambition[bot] - 0.5);
            let factor = 1.0 + config.step;
            quality = if direction < up { old_quality * factor } else { old_quality / factor };
            quality = quality.clamp(1.0, self.best_quality(bot));
        }
        if (quality, every) != (old_quality, old_every) {
            self.work_differently(bot, quality, every);
            self.bots.work_trial[bot].before =
                Some(Before { quality: old_quality, show_every: old_every, income });
        }
    }

    /// Старые наблюдения о цене больше ничего не значат: иначе продавец принял бы перемену за ответ на цену.
    fn work_differently(&mut self, bot: usize, quality: f64, show_every: u32) {
        self.bots.quality[bot] = quality;
        self.bots.show_every[bot] = show_every;
        self.bots.price_search[bot] = PriceSearch::default();
    }

    /// В новом деле мастер начинает с простых вещей.
    pub(crate) fn forget_work(&mut self, bot: usize) {
        self.bots.quality[bot] = 1.0;
        self.bots.show_every[bot] = 1;
        (self.bots.rehearsal_days[bot], self.bots.rehearsed[bot]) = (0, 0.0);
        self.bots.work_trial[bot] = WorkTrial::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::{Goods, UNIT, basics};

    const TAILOR: usize = 0;

    /// Все – опытные портные, качество пробуют по своей воле.
    fn world() -> World {
        let mut world = World::new(default_config()).unwrap();
        world.goods = Goods::new(world.bots.len(), basics(0, 0, 8 * UNIT));
        world.bots.profession.fill(Good::Clothes);
        world.bots.skill[Good::Clothes as usize].fill(1.0);
        world.bots.income.fill(1000.0);
        world
    }

    /// Живёт `days` дней, доход каждого зависит только от того, как он работает.
    fn live(world: &mut World, days: u32, income: impl Fn(&World, usize, u32) -> f64) {
        for day in 0..days {
            world.day += 1;
            for bot in 0..world.bots.len() {
                world.bots.income_today[bot] = income(world, bot, day);
                world.bots.taken_today[bot] = UNIT;
            }
            world.review_work();
        }
    }

    /// Простой мир с известным ответом: больше всего приносит качество 4. Мастера находят его сами,
    /// хотя деньги всё это время дорожают и доходы в монетах падают.
    #[test]
    fn makers_find_the_most_profitable_quality() {
        let mut world = world();
        let profit =
            |quality: f64| 1000.0 / (1.0 + crate::math::pow(crate::math::ln(quality / 4.0).abs(), 2.0));
        for _ in 0..20 {
            let fall = 0.9;
            live(&mut world, 180, |world, bot, _| {
                profit(world.bots.quality[bot]) * world.bots.income[bot] / 1000.0
            });
            world.bots.income.iter_mut().for_each(|income| *income *= fall);
        }
        let mut found = world.bots.quality.clone();
        found.sort_by(f64::total_cmp);
        assert!((3.0..5.2).contains(&found[500]), "{}", found[500]);
        assert!(found[50] > 2.0 && found[950] < 7.0, "{} {}", found[50], found[950]);
    }

    /// Доход вырос – новое остаётся, упал – возвращается старое. Первые дни пробы не в счёт.
    #[test]
    fn trial_is_kept_or_reverted_by_income() {
        let after = |change: f64| {
            let mut world = world();
            let period = world.config.quality.trial_days;
            let settle = world.config.quality.settle_days;
            world.bots.quality.fill(3.0);
            live(&mut world, period, |_, _, _| 1000.0);
            let tried = world.bots.quality[TAILOR];
            assert_ne!(tried, 3.0);
            assert_eq!(world.bots.price_search[TAILOR], PriceSearch::default());
            assert!(world.is_settling(TAILOR));
            live(&mut world, period, |_, _, day| if day < settle { 1e6 } else { 1000.0 * change });
            (tried, world.bots.quality[TAILOR], world.bots.work_trial[TAILOR].before.is_some())
        };
        assert_eq!(after(0.9).1, 3.0);
        assert!(!after(0.9).2, "после возврата мастер заново меряет обычный доход");
        let (tried, kept, trying) = after(1.1);
        assert!(
            trying && kept != 3.0 && (kept / tried - 1.0).abs() < default_config().quality.step + 0.01,
            "{tried} {kept}"
        );
    }

    #[test]
    fn ambitious_try_higher_more_often() {
        let raised = |ambition: f64| {
            let mut world = world();
            world.bots.ambition.fill(ambition);
            world.bots.quality.fill(3.0);
            live(&mut world, 90, |_, _, _| 1000.0);
            world.bots.quality.iter().filter(|&&quality| quality > 3.0).count()
        };
        assert!((200..300).contains(&raised(0.0)), "{}", raised(0.0));
        assert!((700..800).contains(&raised(1.0)), "{}", raised(1.0));
    }

    #[test]
    fn novice_cannot_make_the_best() {
        let highest = |skill: f64| {
            let mut world = world();
            world.bots.skill[Good::Clothes as usize].fill(skill);
            // Чем лучше вещь, тем больше доход.
            live(&mut world, 6000, |world, bot, _| 1000.0 * world.bots.quality[bot]);
            world.bots.quality.iter().copied().fold(0.0, f64::max)
        };
        assert_eq!([highest(0.0), highest(1.0)], [2.0, 10.0]);
    }

    /// По двум-трём проданным вещам судить рано, но и ждать вечно мастер не станет.
    #[test]
    fn rare_sales_make_the_trial_longer() {
        let first_change = |sold: i64| {
            let mut world = world();
            (1..=400).find(|_| {
                world.day += 1;
                world.bots.income_today.fill(1000.0);
                world.bots.taken_today.fill(sold);
                world.review_work();
                world.bots.quality[TAILOR] != 1.0 || world.bots.work_trial[TAILOR].days == 0
            })
        };
        assert_eq!(
            [first_change(UNIT), first_change(UNIT / 20), first_change(0)],
            [Some(90), Some(110), Some(270)]
        );
    }

    #[test]
    fn only_quality_goods_are_tried_and_a_new_job_starts_simple() {
        let mut world = world();
        world.bots.profession[1] = Good::Food;
        world.bots.quality[2] = 5.0;
        world.change_profession(2, Good::Shows).unwrap();
        assert_eq!(world.bots.quality[2], 1.0);
        live(&mut world, 400, |world, bot, _| 1000.0 * world.bots.quality[bot]);
        assert_eq!([world.bots.quality[1], world.bots.quality[2]], [1.0, 1.0]);
        world.config.switches.quality = false;
        let before = world.bots.quality.clone();
        live(&mut world, 400, |world, bot, _| 1000.0 * world.bots.quality[bot]);
        assert_eq!(world.bots.quality, before);
    }

    /// Артист ищет и частоту: здесь выгоднее всего выступать раз в четыре дня.
    #[test]
    fn artist_finds_how_often_to_perform() {
        let mut world = world();
        world.config.switches.quality = false;
        world.bots.profession.fill(Good::Shows);
        live(&mut world, 6000, |world, bot, _| {
            1000.0 - 100.0 * f64::from(world.bots.show_every[bot].abs_diff(4))
        });
        let close = world.bots.show_every.iter().filter(|every| every.abs_diff(4) <= 1).count();
        assert!(close > 950, "{close}");
        assert!(world.bots.show_every.iter().all(|every| (1..=7).contains(every)));
    }
}
