//! Болезни, опыт и уровень жизни по годам: на них смотрят критерии 21–24.

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Hold, WEALTH_GROUPS, World};

/// Первые годы профессии ещё складываются, а потом большинство в одной – уже нарушение.
const SETTLING_DAYS: u32 = 5 * DAYS_PER_YEAR;

#[derive(Default)]
pub struct CareDiary {
    year: CareYear,
    years: Vec<CareYear>,
    /// Самая большая доля ботов в одной профессии после `SETTLING_DAYS`, по концам месяцев.
    crowding: Option<(f64, Good, u32)>,
}

/// Что было за год и что стало к его концу.
#[derive(Clone, Default)]
pub struct CareYear {
    /// По деньгам, от бедных к богатым.
    pub fifths: [CareGroup; WEALTH_GROUPS],
    /// Средний уровень жизни у десятой части ботов с самым низким и у десятой части с самым высоким.
    pub lowest_level: f64,
    pub highest_level: f64,
    pub level: f64,
    pub desired: f64,
    /// Средний опыт в своём деле.
    pub skill: f64,
    /// Доля ботов, у которых есть всё, чего они хотят.
    pub content: f64,
}

/// Болезни за год у пятой части ботов.
#[derive(Clone, Copy, Default)]
pub struct CareGroup {
    pub bot_days: f64,
    /// Сумма тяжести по дням.
    pub illness: f64,
    /// Сняли врачи и прошло само, в долях полной тяжести.
    pub cured: f64,
    pub rested: f64,
}

impl CareGroup {
    /// Какую часть болезней сняли врачи. `None` – никто не болел.
    pub fn cured_share(&self) -> Option<f64> {
        let all = self.cured + self.rested;
        (all > 0.0).then_some(self.cured / all)
    }
}

impl CareYear {
    /// Все показатели с именами для таблицы.
    pub fn named(&self) -> Vec<(String, f64)> {
        let plain = [
            ("lowest_level", self.lowest_level),
            ("highest_level", self.highest_level),
            ("level", self.level),
            ("desired", self.desired),
            ("skill", self.skill),
            ("content", self.content),
        ];
        let mut rows = plain.map(|(name, value)| (name.to_string(), value)).to_vec();
        for (fifth, group) in (1..).zip(&self.fifths) {
            rows.push((format!("illness_fifth{fifth}"), group.illness / group.bot_days.max(1.0)));
            rows.extend(group.cured_share().map(|share| (format!("cured_fifth{fifth}"), share)));
        }
        rows
    }
}

impl CareDiary {
    /// Вызывается каждый вечер.
    pub fn record(&mut self, world: &World) {
        let count = world.bot_professions().len();
        if world.is_available(Good::Medicine) {
            for bot in 0..count {
                let (recovery, group) = (world.recovery(bot), &mut self.year.fifths[world.wealth_fifth(bot)]);
                group.bot_days += 1.0;
                group.illness += recovery.illness;
                group.cured += recovery.cured;
                group.rested += recovery.rested;
            }
        }
        if world.day() > SETTLING_DAYS && world.day().is_multiple_of(DAYS_PER_MONTH) {
            self.count_professions(world);
        }
        if world.day().is_multiple_of(DAYS_PER_YEAR) {
            self.finish_year(world);
        }
    }

    /// Ученики уже ушли из прежнего дела, поэтому считаем их вместе с работниками. У безработного дела нет.
    fn count_professions(&mut self, world: &World) {
        let professions = world.bot_professions();
        for good in Good::ALL {
            let is_here = |&(bot, &own): &(usize, &Good)| own == good && !world.is_jobless(bot);
            let bots = professions.iter().enumerate().filter(is_here).count();
            let share = bots as f64 / professions.len() as f64;
            if self.crowding.is_none_or(|(largest, ..)| share > largest) {
                self.crowding = Some((share, good, world.day()));
            }
        }
    }

    fn finish_year(&mut self, world: &World) {
        let mut year = std::mem::take(&mut self.year);
        let count = world.bot_professions().len();
        let mut levels = Vec::with_capacity(count);
        for bot in 0..count {
            let view = world.bot(bot);
            levels.push(view.level);
            year.desired += view.desired_level / count as f64;
            year.skill += view.skill / count as f64;
            year.content += f64::from(u8::from(world.hold(bot) == Hold::Ceiling)) / count as f64;
        }
        levels.sort_by(f64::total_cmp);
        let mean = |levels: &[f64]| levels.iter().sum::<f64>() / levels.len().max(1) as f64;
        let tenth = count.div_ceil(10);
        year.lowest_level = mean(&levels[..tenth]);
        year.highest_level = mean(&levels[count - tenth..]);
        year.level = mean(&levels);
        self.years.push(year);
    }

    pub fn finish(self) -> (Vec<CareYear>, Option<(f64, Good, u32)>) {
        (self.years, self.crowding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;

    #[test]
    fn year_adds_up_illness_and_sorts_levels() {
        let config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        let mut world = World::new(config).unwrap();
        let mut diary = CareDiary::default();
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
            diary.record(&world);
        }
        let (years, crowding) = diary.finish();
        assert!(crowding.is_none(), "первые пять лет не считаются");
        let year = &years[0];
        assert!(year.lowest_level < year.level && year.level < year.highest_level);
        let sum = |value: fn(&CareGroup) -> f64| year.fifths.iter().map(value).sum::<f64>();
        assert_eq!(sum(|group| group.bot_days), 360_000.0);
        // Чуть меньше двух болезней на бота: пока болеешь, новой не подхватить.
        let ill = sum(|group| group.cured) + sum(|group| group.rested);
        assert!((1700.0..2050.0).contains(&ill), "{ill}");
        assert!(year.named().iter().all(|(_, value)| value.is_finite()));
    }
}
