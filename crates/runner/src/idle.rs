//! Почему замирают деньги: сколько боты могли бы потратить за день и что остановило остальное.

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, SpendingStop, WEALTH_GROUPS, World};

/// Смотрим в конце каждого месяца каждого десятого года: считать это каждый день слишком долго.
const EVERY_YEARS: u32 = 10;

#[derive(Default)]
pub struct IdleDiary {
    year: [IdleGroup; WEALTH_GROUPS],
    years: Vec<(u32, [IdleGroup; WEALTH_GROUPS])>,
}

/// Пятая часть ботов. Всё – суммы денег по дням наблюдений.
#[derive(Clone, Copy, Default)]
pub struct IdleGroup {
    money: f64,
    budget: f64,
    spent: f64,
    tools: f64,
    /// Чьи это деньги: по тому, что остановило их владельца.
    stops: [f64; SpendingStop::ALL.len()],
}

impl IdleGroup {
    /// Доли денег группы.
    fn named(&self) -> Vec<(String, f64)> {
        let share = |sum: f64| sum / self.money.max(1.0);
        let mut rows = vec![
            ("idle_budget".to_string(), share(self.budget)),
            ("idle_spent".to_string(), share(self.spent)),
            ("idle_tools".to_string(), share(self.tools)),
        ];
        let stops = SpendingStop::ALL.iter().zip(self.stops);
        rows.extend(stops.map(|(stop, sum)| (format!("idle_{}", stop.key()), share(sum))));
        rows
    }
}

impl IdleDiary {
    pub fn record(&mut self, world: &World) {
        let day = world.day();
        let year = (day - 1) / DAYS_PER_YEAR + 1;
        if !year.is_multiple_of(EVERY_YEARS) {
            return;
        }
        if day.is_multiple_of(DAYS_PER_MONTH) {
            let stops = world.spending_stops();
            for (bot, money) in world.bot_money().into_iter().enumerate() {
                let group = &mut self.year[world.wealth_fifth(bot)];
                group.money += money as f64;
                group.budget += world.personal_budget(bot) as f64;
                group.stops[stops[bot] as usize] += money as f64;
            }
            for purchase in world.purchases() {
                let group = &mut self.year[world.wealth_fifth(purchase.buyer)];
                let spent = if purchase.good == Good::Tools { &mut group.tools } else { &mut group.spent };
                *spent += purchase.cost as f64;
            }
        }
        if day.is_multiple_of(DAYS_PER_YEAR) {
            self.years.push((year, std::mem::take(&mut self.year)));
        }
    }

    pub fn finish(self) -> Vec<(u32, Vec<(String, f64)>)> {
        let named = |groups: [IdleGroup; WEALTH_GROUPS]| {
            let rows = (1..).zip(groups).flat_map(|(fifth, group): (usize, _)| {
                group.named().into_iter().map(move |(name, value)| (format!("{name}_fifth{fifth}"), value))
            });
            rows.collect()
        };
        self.years.into_iter().map(|(year, groups)| (year, named(groups))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;

    /// У каждого бота одна причина, поэтому деньги групп делятся между причинами без остатка.
    #[test]
    fn stops_split_all_the_money() {
        let mut config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        config.population = 100;
        let mut world = World::new(config).unwrap();
        let mut diary = IdleDiary::default();
        for _ in 0..10 * DAYS_PER_YEAR {
            world.step().unwrap();
            diary.record(&world);
        }
        let years = diary.finish();
        assert_eq!(years.len(), 1);
        for fifth in 1..=WEALTH_GROUPS {
            let value = |name: &str| {
                let name = format!("idle_{name}_fifth{fifth}");
                years[0].1.iter().find(|row| row.0 == name).unwrap().1
            };
            let stops: f64 = SpendingStop::ALL.iter().map(|stop| value(stop.key())).sum();
            assert!((stops - 1.0).abs() < 1e-9, "{stops}");
            assert!(value("budget") > 0.0 && value("budget") <= 0.02 + 1e-9);
        }
    }
}
