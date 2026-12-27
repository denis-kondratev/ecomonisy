//! Наймы: сколько продавал мастер до первого работника и после, сколько наёмных осталось через полгода и почему
//! ушли остальные. На это смотрит критерий 32.

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, DepartureReason, Good, World};

/// Через столько дней смотрим, остался ли работник.
pub const KEPT_DAYS: u32 = 180;
/// Годы, наймы которых судит критерий 32.
const JUDGED_YEARS: std::ops::RangeInclusive<u32> = 2..=9;
/// Столько месяцев до и после первого найма смотрим на продажи.
pub const MONTHS: usize = 6;
const WINDOW: usize = MONTHS * DAYS_PER_MONTH as usize;

/// Средние за день по месяцам, в единицах. `None` – мастер занимался этим делом не весь месяц.
pub type Monthly = [Option<f64>; MONTHS];

pub struct HireRecord {
    pub day: u32,
    pub owner: usize,
    pub good: Good,
    /// Сколько дней работник пробыл в фирме и почему ушёл. `None` – всё ещё там.
    pub left: Option<(u32, DepartureReason)>,
    /// Продажи и выпуск дела. Есть только у первого найма фирмы.
    pub business: Option<Business>,
}

/// Месяцы отсчитываются от найма: первый – ближайший к нему.
#[derive(Default)]
pub struct Business {
    pub sold_before: Monthly,
    pub sold_after: Monthly,
    pub made_before: Monthly,
    pub made_after: Monthly,
}

impl HireRecord {
    pub fn year(&self) -> u32 {
        (self.day - 1) / DAYS_PER_YEAR + 1
    }

    /// Остался ли работник через полгода. `None` – прогон кончился раньше.
    pub fn is_kept(&self, last_day: u32) -> Option<bool> {
        (self.day + KEPT_DAYS <= last_day).then(|| self.left.is_none_or(|(days, _)| days >= KEPT_DAYS))
    }
}

/// Продажи и выпуск одного мастера за последние полгода.
#[derive(Clone)]
struct Recent {
    good: Good,
    /// Сколько дней подряд он занят этим делом.
    days: u32,
    /// `[продано, сделано]` по дням, запись идёт по кругу.
    daily: [[f32; 2]; WINDOW],
}

/// Первый найм, после которого ещё не прошло полгода.
struct Watch {
    record: usize,
    good: Good,
    sums: [f64; 2],
}

#[derive(Default)]
pub struct HireDiary {
    recent: Vec<Recent>,
    sold: Vec<f64>,
    watched: Vec<Watch>,
    /// Наймы, где работник ещё не ушёл: номер записи и бота.
    open: Vec<(usize, usize)>,
    records: Vec<HireRecord>,
}

impl HireDiary {
    /// Вызывается каждый вечер.
    pub fn record(&mut self, world: &World) {
        if !world.config().switches.firms {
            return;
        }
        let professions = world.bot_professions();
        self.note_day(world);
        self.watch(world);
        for hire in world.hires() {
            let good = professions[hire.owner];
            let record = self.records.len();
            let business = hire.is_first.then(|| {
                self.watched.push(Watch { record, good, sums: [0.0; 2] });
                let [sold_before, made_before] =
                    [0, 1].map(|kind| self.before(hire.owner, world.day(), kind));
                Business { sold_before, made_before, ..Business::default() }
            });
            self.open.push((record, hire.worker));
            self.records.push(HireRecord { day: world.day(), owner: hire.owner, good, left: None, business });
        }
        for departure in world.departures() {
            let records = &self.records;
            let is_same = |&(record, worker): &(usize, usize)| {
                worker == departure.worker && records[record].owner == departure.owner
            };
            let place = self.open.iter().position(is_same).expect("ушёл тот, кого нанимали");
            let (record, _) = self.open.swap_remove(place);
            let record = &mut self.records[record];
            record.left = Some((world.day() - record.day, departure.reason));
        }
    }

    fn note_day(&mut self, world: &World) {
        let professions = world.bot_professions();
        self.sold.clear();
        self.sold.resize(professions.len(), 0.0);
        for purchase in world.purchases() {
            if professions[purchase.seller] == purchase.good {
                self.sold[purchase.seller] += purchase.qty as f64 / 1000.0;
            }
        }
        let empty = Recent { good: Good::Food, days: 0, daily: [[0.0; 2]; WINDOW] };
        self.recent.resize(professions.len(), empty);
        for (bot, recent) in self.recent.iter_mut().enumerate() {
            if recent.good != professions[bot] || !works_alone_or_owns(world, bot) {
                (recent.good, recent.days) = (professions[bot], 0);
            }
            if works_alone_or_owns(world, bot) {
                recent.days += 1;
            }
            recent.daily[world.day() as usize % WINDOW] =
                [self.sold[bot] as f32, world.made_today(bot) as f32];
        }
    }

    /// Месяцы, которые закончились сегодня вечером.
    fn before(&self, owner: usize, today: u32, kind: usize) -> Monthly {
        let recent = &self.recent[owner];
        std::array::from_fn(|month| {
            let days = month as u32 * DAYS_PER_MONTH..(month as u32 + 1) * DAYS_PER_MONTH;
            (recent.days >= days.end).then(|| {
                let sum: f64 =
                    days.map(|ago| f64::from(recent.daily[(today - ago) as usize % WINDOW][kind])).sum();
                sum / f64::from(DAYS_PER_MONTH)
            })
        })
    }

    fn watch(&mut self, world: &World) {
        let (records, sold) = (&mut self.records, &self.sold);
        self.watched.retain_mut(|watch| {
            let record = &mut records[watch.record];
            let owner = record.owner;
            if world.bot_professions()[owner] != watch.good || !works_alone_or_owns(world, owner) {
                return false;
            }
            watch.sums[0] += sold[owner];
            watch.sums[1] += world.made_today(owner);
            let days = world.day() - record.day;
            if !days.is_multiple_of(DAYS_PER_MONTH) {
                return true;
            }
            let month = (days / DAYS_PER_MONTH) as usize - 1;
            let business = record.business.as_mut().expect("смотрим только за первыми наймами");
            let [sold, made] = std::mem::take(&mut watch.sums).map(|sum| sum / f64::from(DAYS_PER_MONTH));
            (business.sold_after[month], business.made_after[month]) = (Some(sold), Some(made));
            month + 1 < MONTHS
        });
    }

    pub fn finish(self) -> Vec<HireRecord> {
        self.records
    }
}

fn works_alone_or_owns(world: &World, bot: usize) -> bool {
    world.employer(bot).is_none() && !world.is_jobless(bot) && !world.is_training(bot)
}

/// Доля нанятых за годы 2–9, кто через полгода в той же фирме. `None` – никого не нанимали.
pub fn kept_share(records: &[HireRecord], last_day: u32) -> Option<f64> {
    let judged = records.iter().filter(|record| JUDGED_YEARS.contains(&record.year()));
    share(judged.filter_map(|record| record.is_kept(last_day)))
}

fn share(kept: impl Iterator<Item = bool>) -> Option<f64> {
    let (kept, all) = kept.fold((0, 0), |(kept, all), is_kept| (kept + u32::from(is_kept), all + 1));
    (all > 0).then(|| f64::from(kept) / f64::from(all))
}

/// Сводка по всем прогонам: наймы и день, которым кончился прогон.
pub fn summary(runs: &[(&[HireRecord], u32)]) -> Vec<String> {
    let all = || runs.iter().flat_map(|&(records, last)| records.iter().map(move |record| (record, last)));
    let mut lines = vec!["товар: наймов, из них осталось через полгода".to_string()];
    let mut describe = |name: &str, good: Option<Good>| {
        let ours = || all().filter(|(record, _)| good.is_none_or(|good| record.good == good));
        if let Some(kept) = share(ours().filter_map(|(record, last)| record.is_kept(last))) {
            lines.push(format!("  {name}: {}, {:.0}%", ours().count(), kept * 100.0));
        }
    };
    describe("все", None);
    Good::ALL.into_iter().for_each(|good| describe(good.key(), Some(good)));

    lines.push("почему ушли раньше полугода:".into());
    let early = |reason| {
        let is_early =
            |record: &HireRecord| record.left.is_some_and(|(days, why)| days < KEPT_DAYS && why == reason);
        all().filter(|(record, last)| is_early(record) && record.is_kept(*last).is_some()).count()
    };
    lines.extend(DepartureReason::ALL.map(|reason| format!("  {}: {}", reason.key(), early(reason))));

    lines.push(
        "первый найм, продажи в день: за 6-й, 3-й и последний месяц до него, за 1-й, 3-й и 6-й после".into(),
    );
    for good in Good::ALL {
        // Берём только тех, кто всё это время занимался одним делом: иначе месяцы не сравнить.
        let whole: Vec<[f64; 6]> = all()
            .filter(|(record, _)| record.good == good)
            .filter_map(|(record, _)| {
                let business = record.business.as_ref()?;
                let (before, after) = (business.sold_before, business.sold_after);
                Some([before[5]?, before[2]?, before[0]?, after[0]?, after[2]?, after[5]?])
            })
            .collect();
        if whole.is_empty() {
            continue;
        }
        let means: [String; 6] = std::array::from_fn(|month| {
            format!("{:.2}", whole.iter().map(|sold| sold[month]).sum::<f64>() / whole.len() as f64)
        });
        lines.push(format!("  {}: {} (наймов {})", good.key(), means.join(", "), whole.len()));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;

    fn record(day: u32, left: Option<u32>) -> HireRecord {
        let left = left.map(|days| (days, DepartureReason::Stale));
        HireRecord { day, owner: 0, good: Good::Food, left, business: None }
    }

    #[test]
    fn only_hires_of_years_two_to_nine_are_judged() {
        let year = DAYS_PER_YEAR;
        let last = 10 * year;
        assert_eq!(kept_share(&[record(year, None), record(9 * year + 1, None)], last), None);
        let hires = [record(year + 1, None), record(9 * year, Some(179)), record(400, Some(180))];
        assert!((kept_share(&hires, last).unwrap() - 2.0 / 3.0).abs() < 1e-12);
        assert_eq!(kept_share(&[record(500, None)], 679), None, "полгода ещё не прошло");
        assert_eq!(kept_share(&[record(500, None)], 680), Some(1.0));
    }

    /// Дневник сходится с миром: кто не ушёл, тот и сейчас работает у нанявшего.
    #[test]
    fn diary_agrees_with_the_world() {
        let mut config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        (config.firms.open_chance, config.firms.risk) = (1.0, 1.0);
        (config.goods.food.initial_share, config.goods.clothes.initial_share) = (0.7, 0.3);
        let mut world = World::new(config).unwrap();
        let mut diary = HireDiary::default();
        for _ in 0..2 * DAYS_PER_YEAR {
            world.step().unwrap();
            diary.record(&world);
        }
        let employed = (0..1000).filter(|&bot| world.employer(bot).is_some()).count();
        assert_eq!(diary.open.len(), employed);
        for &(record, worker) in &diary.open {
            assert_eq!(world.employer(worker), Some(diary.records[record].owner));
        }
        let records = diary.finish();
        assert_eq!(records.iter().filter(|record| record.left.is_none()).count(), employed);
        let first = records.iter().filter_map(|record| record.business.as_ref());
        let whole =
            first.filter(|business| business.sold_before[0].is_some() && business.sold_after[5].is_some());
        assert!(whole.count() > 0);
        assert!(!summary(&[(&records, world.day())]).is_empty());
    }
}
