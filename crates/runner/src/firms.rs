//! Фирмы, работники и безработные по годам: на них смотрят критерии 28, 29 и 31.

use economy_core::{
    ClosureReason, DAYS_PER_MONTH, DAYS_PER_YEAR, Good, HiringBarrier, Meetings, NewcomerCase, WEALTH_GROUPS,
    World,
};

/// Размеры фирм по числу работников: нижняя граница и имя.
const SIZES: [(u32, &str); 5] = [(1, "1"), (2, "2_4"), (5, "5_9"), (10, "10_14"), (15, "15_20")];

#[derive(Default)]
pub struct FirmDiary {
    totals: Totals,
    /// Сколько фирм с работниками закрылось с начала мира.
    closed: u32,
    years: Vec<FirmYear>,
}

/// Кем бот был в этот день.
const ROLES: [&str; 4] = ["masters", "owners", "hired", "jobless"];

/// Суммы за год.
#[derive(Default)]
struct Totals {
    /// По порядку `ROLES`: дни, голодные дни и доход.
    roles: [(f64, f64, f64); ROLES.len()],
    /// Голодные дни пятых частей по деньгам.
    hungry_fifths: [f64; WEALTH_GROUPS],
    /// Продано за год каждым мастером: `[товар][бот]`, в штуках.
    sold: [Vec<f64>; Good::COUNT],
    /// Из всех продаж – у фирм с работниками.
    sold_by_firms: [f64; Good::COUNT],
    /// Заработано работниками, выручка фирм и то, что принесли работники.
    wages: f64,
    revenue: f64,
    contribution: f64,
    /// Дни людей в фирмах с работниками и во сколько раз больше они успевали, сумма по дням.
    team_days: f64,
    speedup: f64,
    /// Что мешало нанять первого работника, по товарам и `HiringBarrier::ALL`: сумма по месяцам.
    barriers: [[f64; HiringBarrier::ALL.len()]; Good::COUNT],
    /// Почему новичок окупается или нет: мастера без фирмы, чей товар разбирают, по товарам и месяцам.
    newcomers: [Vec<NewcomerCase>; Good::COUNT],
    /// Встречи покупателей с продавцами по товарам.
    meetings: [Meetings; Good::COUNT],
    closed: [f64; ClosureReason::ALL.len()],
    closed_days: f64,
    closed_workers: f64,
    /// Долги разорившихся в день закрытия.
    unpaid: f64,
}

#[derive(Clone, Default)]
pub struct FirmYear {
    /// Фирмы хотя бы с двумя работниками в конце года.
    pub teams: f64,
    /// Сколько фирм с работниками закрылось с начала мира.
    pub closed: f64,
    /// Средняя за год доля безработных.
    pub jobless: f64,
    /// Амбициозность владельцев минус работников в конце года. `None` – некого сравнивать.
    pub ambition_gap: Option<f64>,
    pub rows: Vec<(String, f64)>,
}

impl FirmYear {
    pub fn value(&self, name: &str) -> Option<f64> {
        self.named().into_iter().find(|(key, _)| key == name).map(|(_, value)| value)
    }

    pub fn named(&self) -> Vec<(String, f64)> {
        let mut rows = self.rows.clone();
        rows.extend([
            ("teams".to_string(), self.teams),
            ("closed_total".to_string(), self.closed),
            ("jobless".to_string(), self.jobless),
        ]);
        rows.extend(self.ambition_gap.map(|gap| ("ambition_gap".to_string(), gap)));
        rows
    }
}

fn has_workers(world: &World, bot: usize) -> bool {
    world.firm_view(bot).is_some_and(|firm| firm.workers > 0)
}

fn role(world: &World, bot: usize) -> usize {
    match (world.is_jobless(bot), world.employer(bot)) {
        (true, _) => 3,
        (_, Some(_)) => 2,
        _ if has_workers(world, bot) => 1,
        _ => 0,
    }
}

impl FirmDiary {
    /// Вызывается каждый вечер.
    pub fn record(&mut self, world: &World) {
        let count = world.bot_professions().len();
        let totals = &mut self.totals;
        for bot in 0..count {
            let hungry = f64::from(u8::from(world.is_hungry(bot)));
            let sums = &mut totals.roles[role(world, bot)];
            *sums = (sums.0 + 1.0, sums.1 + hungry, sums.2 + world.income_today(bot));
            totals.hungry_fifths[world.wealth_fifth(bot)] += hungry;
            if let Some(firm) = world.firm_view(bot) {
                totals.contribution += firm.contribution;
                totals.wages += firm.payroll;
                if firm.workers > 0 {
                    let people = f64::from(firm.workers) + 1.0;
                    totals.team_days += people;
                    totals.speedup += people * firm.speedup;
                }
            }
        }
        for purchase in world.purchases() {
            let (good, units) = (purchase.good as usize, purchase.qty as f64 / 1000.0);
            let sold = &mut totals.sold[good];
            sold.resize(count, 0.0);
            sold[purchase.seller] += units;
            let is_own = world.bot_professions()[purchase.seller] == purchase.good;
            if is_own && has_workers(world, purchase.seller) {
                totals.sold_by_firms[good] += units;
                totals.revenue += purchase.cost as f64;
            }
        }
        if world.day().is_multiple_of(DAYS_PER_MONTH) && world.config().switches.firms {
            for bot in 0..count {
                if let Some(barrier) = world.hiring_barrier(bot) {
                    totals.barriers[world.bot_professions()[bot] as usize][barrier as usize] += 1.0;
                }
                if let Some(case) = world.newcomer_case(bot) {
                    totals.newcomers[world.bot_professions()[bot] as usize].push(case);
                }
            }
        }
        for (sum, today) in totals.meetings.iter_mut().zip(world.meetings()) {
            sum.all += today.all;
            sum.unavoidable += today.unavoidable;
            sum.firms += today.firms;
            sum.unavoidable_firms += today.unavoidable_firms;
        }
        for closure in world.closures() {
            totals.closed[closure.reason as usize] += 1.0;
            totals.unpaid += closure.debt as f64;
            // Кто никого не нанял, фирмой так и не стал.
            if closure.reason != ClosureReason::NeverHired {
                self.closed += 1;
                totals.closed_days += f64::from(closure.days);
                totals.closed_workers += f64::from(closure.most_workers);
            }
        }
        if world.day().is_multiple_of(DAYS_PER_YEAR) {
            self.finish_year(world);
        }
    }

    fn finish_year(&mut self, world: &World) {
        let totals = std::mem::take(&mut self.totals);
        let count = world.bot_professions().len();
        let (days, bots) = (f64::from(DAYS_PER_YEAR), count as f64);
        let share = |part: f64, whole: f64| if whole > 0.0 { part / whole } else { 0.0 };
        let mut year = FirmYear {
            closed: f64::from(self.closed),
            jobless: totals.roles[3].0 / days / bots,
            ..FirmYear::default()
        };
        let (mut ambition, mut sizes, mut largest) = ([(0.0, 0.0); ROLES.len()], [0.0; SIZES.len()], 0);
        let (mut firms, mut hired) = ([0.0; Good::COUNT], [0.0; Good::COUNT]);
        for bot in 0..count {
            let sums = &mut ambition[role(world, bot)];
            *sums = (sums.0 + world.bot(bot).ambition, sums.1 + 1.0);
            let workers = world.firm_view(bot).map_or(0, |firm| firm.workers);
            if let Some(size) = SIZES.iter().rposition(|&(from, _)| workers >= from) {
                let good = world.bot_professions()[bot] as usize;
                (sizes[size], firms[good]) = (sizes[size] + 1.0, firms[good] + 1.0);
                hired[good] += f64::from(workers);
                year.teams += f64::from(u8::from(workers >= 2));
                largest = largest.max(workers);
            }
        }
        let mean = |role: usize| (ambition[role].1 > 0.0).then(|| ambition[role].0 / ambition[role].1);
        year.ambition_gap = mean(1).zip(mean(2)).map(|(owners, workers)| owners - workers);
        let mut add = |name: String, value: f64| year.rows.push((name, value));
        add("firms".into(), firms.iter().sum());
        add("hired".into(), hired.iter().sum());
        add("largest".into(), f64::from(largest));
        for (place, (_, name)) in SIZES.iter().enumerate() {
            add(format!("size_{name}"), sizes[place]);
        }
        for (role, name) in ROLES.iter().enumerate() {
            let (role_days, hungry, income) = totals.roles[role];
            // Средние есть только у тех, кто был.
            if role_days > 0.0 {
                add(format!("hungry_{name}"), hungry / role_days);
                add(format!("income_{name}"), income / role_days);
            }
            add(format!("days_{name}"), role_days / days);
        }
        for (fifth, hungry) in (1..).zip(totals.hungry_fifths) {
            add(format!("hungry_fifth{fifth}"), hungry / days / bots * WEALTH_GROUPS as f64);
        }
        for reason in ClosureReason::ALL {
            add(format!("closed_{}", reason.key()), totals.closed[reason as usize]);
        }
        let closed: f64 = ClosureReason::ALL
            .iter()
            .filter(|&&reason| reason != ClosureReason::NeverHired)
            .map(|&reason| totals.closed[reason as usize])
            .sum();
        if closed > 0.0 {
            add("closed_days".into(), totals.closed_days / closed);
            add("closed_workers".into(), totals.closed_workers / closed);
        }
        if totals.team_days > 0.0 {
            add("speedup".into(), totals.speedup / totals.team_days);
        }
        if totals.wages > 0.0 {
            add("wage".into(), totals.wages / totals.roles[2].0.max(1.0));
            add("wage_share".into(), share(totals.wages, totals.revenue));
            add("wage_to_contribution".into(), share(totals.wages, totals.contribution));
            add("unpaid".into(), totals.unpaid / totals.wages);
        }
        for good in Good::ALL {
            let (key, sold) = (good.key(), &totals.sold[good as usize]);
            let all: f64 = sold.iter().sum();
            let barriers = totals.barriers[good as usize];
            if barriers.iter().any(|&masters| masters > 0.0) {
                for barrier in HiringBarrier::ALL {
                    let masters = barriers[barrier as usize] / 12.0;
                    add(format!("barrier_{}_{key}", barrier.key()), masters);
                }
            }
            let cases = &totals.newcomers[good as usize];
            if !cases.is_empty() {
                newcomer_rows(cases)
                    .into_iter()
                    .for_each(|(name, value)| add(format!("newcomer_{name}_{key}"), value));
            }
            // Встречи, где покупатель обошёл всех: там прилавки фирмы ничего не дают.
            let meetings = totals.meetings[good as usize];
            if meetings.all > 0 {
                add(format!("unavoidable_{key}"), meetings.unavoidable as f64 / meetings.all as f64);
                add(format!("met_firms_{key}"), meetings.firms as f64 / meetings.all as f64);
            }
            if meetings.firms > 0 {
                let part = meetings.unavoidable_firms as f64 / meetings.firms as f64;
                add(format!("unavoidable_firms_{key}"), part);
            }
            add(format!("firms_{key}"), firms[good as usize]);
            add(format!("hired_{key}"), hired[good as usize]);
            if all > 0.0 {
                add(format!("sold_by_firms_{key}"), totals.sold_by_firms[good as usize] / all);
                add(format!("top_seller_{key}"), sold.iter().copied().fold(0.0, f64::max) / all);
                let mut largest = sold.clone();
                largest.sort_by(|a, b| b.total_cmp(a));
                add(format!("top10_sellers_{key}"), largest.iter().take(10).sum::<f64>() / all);
                let sellers = sold.iter().filter(|&&units| units > 0.0).count();
                add(format!("sellers_{key}"), sellers as f64);
            }
        }
        self.years.push(year);
    }

    pub fn finish(self) -> Vec<FirmYear> {
        self.years
    }
}

/// Средние по мастерам и месяцам. Отношения сначала считаются у каждого мастера: иначе всё решали бы богатые.
fn newcomer_rows(cases: &[NewcomerCase]) -> Vec<(String, f64)> {
    let count = cases.len() as f64;
    let mean = |value: fn(&NewcomerCase) -> f64| cases.iter().map(value).sum::<f64>() / count;
    let values = [
        ("cases", count / 12.0),
        ("price", mean(|case| case.price)),
        ("share", mean(|case| case.share)),
        ("tools", mean(|case| case.tools)),
        ("machines", mean(|case| f64::from(case.machines))),
        ("revenue", mean(|case| case.revenue)),
        ("contribution", mean(|case| case.contribution)),
        ("wage", mean(|case| case.wage)),
        ("trade_wage", mean(|case| case.trade_wage)),
        ("worth", mean(|case| case.contribution / case.wage)),
        ("own_tools", mean(|case| case.own_tools)),
        ("own_machines", mean(|case| f64::from(case.own_machines))),
        ("own_craft", mean(|case| case.own_craft)),
        ("own_income", mean(|case| case.own_income)),
    ];
    let mut rows = values.map(|(name, value)| (name.to_string(), value)).to_vec();
    for (place, &name) in NewcomerCase::CHANGES.iter().enumerate() {
        rows.push((
            format!("pays_{name}"),
            cases.iter().filter(|case| case.pays_off[place]).count() as f64 / count,
        ));
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;

    /// Чтобы не ждать годы, в мире много смелых портных, которые решаются сразу.
    fn years(firms: bool) -> Vec<FirmYear> {
        let mut config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        config.switches.firms = firms;
        config.firms.open_chance = 1.0;
        config.firms.risk = 1.0;
        config.goods.food.initial_share = 0.7;
        config.goods.clothes.initial_share = 0.3;
        let mut world = World::new(config).unwrap();
        let mut diary = FirmDiary::default();
        for _ in 0..2 * DAYS_PER_YEAR {
            world.step().unwrap();
            diary.record(&world);
        }
        diary.finish()
    }

    fn value(year: &FirmYear, name: &str) -> f64 {
        year.value(name).unwrap_or_else(|| panic!("нет {name}"))
    }

    #[test]
    fn year_adds_up_firms_and_workers() {
        let years = years(true);
        assert_eq!(years.len(), 2);
        let year = &years[1];
        let sum = |prefix: &str, names: &[&str]| -> f64 {
            names.iter().map(|name| value(year, &format!("{prefix}_{name}"))).sum()
        };
        let goods = Good::ALL.map(Good::key);
        assert!(value(year, "firms") > 0.0);
        assert_eq!(value(year, "firms"), sum("firms", &goods));
        assert_eq!(value(year, "firms"), sum("size", &SIZES.map(|(_, name)| name)));
        assert_eq!(value(year, "hired"), sum("hired", &goods));
        assert!((sum("days", &ROLES) - 1000.0).abs() < 1e-6);
        assert!(value(year, "wage") > 0.0 && value(year, "wage_share") > 0.0);
        assert!((0.0..=1.0).contains(&value(year, "sold_by_firms_clothes")));
        assert!(value(year, "newcomer_cases_clothes") > 0.0 && value(year, "newcomer_wage_clothes") > 0.0);
        assert!((1.0..2.0).contains(&value(year, "speedup")));
        assert!((0.0..=1.0).contains(&value(year, "newcomer_pays_as_is_clothes")));
        assert!(years[0].closed <= year.closed && year.ambition_gap.is_some());
        assert!(year.named().iter().all(|(_, value)| value.is_finite()));
    }

    #[test]
    fn world_without_firms_has_only_masters() {
        let years = years(false);
        let year = &years[1];
        assert_eq!((year.teams, year.closed, year.jobless), (0.0, 0.0, 0.0));
        assert!(year.ambition_gap.is_none());
        assert_eq!(value(year, "days_masters"), 1000.0);
    }
}
