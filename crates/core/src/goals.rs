//! Желаемый доход и амбициозность (раздел 6 описания).

use crate::math::pow;
use crate::{Good, World};

impl World {
    /// Раз в месяц, в свой день: достиг цели – она растёт, у амбициозных быстрее, не достиг – медленно
    /// снижается. Ниже скромной цели и выше личного потолка она не бывает.
    pub(crate) fn review_goals(&mut self) {
        if !self.config.switches.desired_income {
            return;
        }
        for bot in 0..self.bots.len() {
            if !self.is_decision_day(bot) {
                continue;
            }
            let config = &self.config.ambition;
            let factor = if self.is_content(bot) {
                1.0 + config.growth * self.bots.ambition[bot]
            } else {
                1.0 - config.decline
            };
            let ceiling = self.goal_ceiling(bot);
            self.bots.goal[bot] = (self.bots.goal[bot] * factor).clamp(config.modest_goal, ceiling);
        }
    }

    /// Больше этого бот не захочет: от `modest_goal` у самых скромных до `top_goal` у самых амбициозных.
    fn goal_ceiling(&self, bot: usize) -> f64 {
        let config = &self.config.ambition;
        config.modest_goal * pow(config.top_goal / config.modest_goal, self.bots.ambition[bot])
    }

    /// Цель в деньгах. Она измеряется в стоимости дневной еды, поэтому не зависит от общего уровня цен.
    pub(crate) fn desired_income(&self, bot: usize) -> f64 {
        self.bots.goal[bot] * self.config.consumption.food_per_day * self.market_price[Good::Food as usize]
    }

    /// Довольный бот не ищет лучшей цены и другой профессии.
    pub(crate) fn is_content(&self, bot: usize) -> bool {
        self.config.switches.desired_income && self.bots.income[bot] >= self.desired_income(bot)
    }

    /// Какой доли желаемого дохода не хватает, от 0 до 1.
    pub(crate) fn shortfall(&self, bot: usize) -> f64 {
        if !self.config.switches.desired_income {
            return 0.0;
        }
        (1.0 - self.bots.income[bot] / self.desired_income(bot)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DAYS_PER_MONTH;
    use crate::config::default_config;

    /// У всех сегодня день решений, цель – 3 дневные еды.
    fn world() -> World {
        let mut world = World::new(default_config()).unwrap();
        world.day = DAYS_PER_MONTH;
        world.bots.review_day.fill(0);
        world.bots.work_days.fill(DAYS_PER_MONTH);
        world.bots.goal.fill(3.0);
        world.bots.ambition.fill(0.9);
        world
    }

    fn set_income(world: &mut World, times_goal: f64) {
        for bot in 0..world.bots.len() {
            world.bots.income[bot] = world.desired_income(bot) * times_goal;
        }
    }

    #[test]
    fn goal_grows_after_success_faster_for_the_ambitious() {
        let mut world = world();
        world.bots.ambition[1] = 0.5;
        set_income(&mut world, 1.0);
        world.review_goals();
        assert!(world.bots.goal[0] > world.bots.goal[1] && world.bots.goal[1] > 3.0);
    }

    #[test]
    fn goal_slowly_falls_after_failure_but_not_below_modest() {
        let mut world = world();
        set_income(&mut world, 0.9);
        world.review_goals();
        assert!(world.bots.goal[0] < 3.0 && world.bots.goal[0] > 2.5, "{}", world.bots.goal[0]);
        world.bots.income.fill(0.0);
        for _ in 0..1000 {
            world.review_goals();
        }
        assert_eq!(world.bots.goal[0], world.config.ambition.modest_goal);
    }

    /// Сколько ни зарабатывай, цель упирается в потолок: у скромного – еда и немного сверху.
    #[test]
    fn ceiling_depends_on_ambition() {
        let mut world = world();
        world.bots.ambition[..3].copy_from_slice(&[0.0, 0.5, 1.0]);
        world.bots.income.fill(1e9);
        for _ in 0..1000 {
            world.review_goals();
        }
        let config = &world.config.ambition;
        let goal = &world.bots.goal;
        assert_eq!(goal[0], config.modest_goal);
        assert!(goal[0] < goal[1] && goal[1] < goal[2]);
        assert!((goal[2] - config.top_goal).abs() < 1e-9);
    }

    /// Все цены и доходы выросли в 10 раз – доволен ровно тот же, кто и раньше.
    #[test]
    fn goal_does_not_depend_on_the_price_level() {
        let mut world = world();
        world.bots.income[0] = world.desired_income(0) * 0.8;
        let before = world.shortfall(0);
        world.market_price = world.market_price.map(|price| price * 10.0);
        assert!(world.shortfall(0) > before);
        world.bots.income[0] *= 10.0;
        assert!((world.shortfall(0) - before).abs() < 1e-9 && (before - 0.2).abs() < 1e-9);
    }

    #[test]
    fn goals_are_reviewed_monthly_by_those_who_work() {
        let mut world = world();
        world.bots.income.fill(1e9);
        world.bots.review_day[0] = 1;
        world.bots.training_left[1] = 5;
        world.bots.work_days[2] = DAYS_PER_MONTH - 1;
        world.review_goals();
        assert_eq!(world.bots.goal[..3], [3.0; 3]);
        assert!(world.bots.goal[3] > 3.0);

        world.config.switches.desired_income = false;
        let before = world.bots.goal.clone();
        world.review_goals();
        assert_eq!(world.bots.goal, before);
        assert!(!world.is_content(0) && world.shortfall(0) == 0.0);
    }

    #[test]
    fn ambition_is_bell_shaped_and_independent() {
        let mut config = default_config();
        config.population = 20_000;
        let world = World::new(config).unwrap();
        let ambition = &world.bots.ambition;
        let share = |from: f64, to: f64| {
            ambition.iter().filter(|&&a| a >= from && a < to).count() as f64 / ambition.len() as f64
        };
        assert!(ambition.iter().all(|a| (0.0..=1.0).contains(a)));
        assert!(share(0.4, 0.6) > 3.0 * share(0.0, 0.2), "крайние характеры редки");
        assert!((share(0.0, 0.5) - 0.5).abs() < 0.02);

        let money: Vec<f64> = world.bot_money().iter().map(|&money| money as f64).collect();
        let others = [&world.bots.resolve, &money].into_iter().chain(&world.bots.talent);
        for other in others {
            // У 20 тысяч ботов случайная корреляция – около 0,007.
            assert!(correlation(ambition, other).abs() < 0.03);
        }
    }

    fn correlation(a: &[f64], b: &[f64]) -> f64 {
        let mean = |values: &[f64]| values.iter().sum::<f64>() / values.len() as f64;
        let (mean_a, mean_b) = (mean(a), mean(b));
        let product = |x: &[f64], mx: f64, y: &[f64], my: f64| -> f64 {
            x.iter().zip(y).map(|(x, y)| (x - mx) * (y - my)).sum()
        };
        product(a, mean_a, b, mean_b) / (product(a, mean_a, a, mean_a) * product(b, mean_b, b, mean_b)).sqrt()
    }
}
