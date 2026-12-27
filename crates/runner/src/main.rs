//! Консоль: серия прогонов с разными seed, выгрузка показателей в CSV и проверка критериев этапа.

mod care;
mod check;
mod firms;
mod growth;
mod hires;
mod idle;
mod quality;
mod table;
mod trade;
mod trend;
mod wealth;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use care::{CareDiary, CareYear};
use clap::Parser;
use economy_core::{BotView, DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Hold, Money, Stats, World, WorldConfig};
use firms::{FirmDiary, FirmYear};
use growth::SkillDiary;
use hires::{HireDiary, HireRecord};
use idle::IdleDiary;
use quality::{QualityDiary, QualityYear};
use rayon::prelude::*;
use trade::{TradeDiary, TradeYear};
use trend::{Trend, TrendDiary};
use wealth::{GroupYear, RichSellers, WealthDiary};

/// Сколько раз замеряем скорость. Берём лучший результат: остальные портит загрузка компьютера.
const SPEED_RUNS: u32 = 3;

/// Первый год – прогрев, в критериях не участвует.
const WARMUP_DAYS: u32 = DAYS_PER_YEAR;

/// Первая волна телефонов: сравнивать с ней цены и продажи нельзя.
const PHONE_WAVE_DAYS: u32 = 2 * DAYS_PER_YEAR;

#[derive(Parser)]
#[command(name = "economy", about = "Прогон симуляции без графики")]
struct Args {
    /// Файл с параметрами мира
    #[arg(long, default_value = "configs/default.toml")]
    config: PathBuf,
    /// Сколько лет прожить
    #[arg(long, default_value_t = 10)]
    years: u32,
    /// Число прогонов: seed из файла и следующие за ним. По умолчанию 1, с --check – 20
    #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
    seeds: Option<u32>,
    /// Куда записать показатели за каждый месяц
    #[arg(long)]
    csv: Option<PathBuf>,
    /// Куда записать данные каждого бота за каждый год
    #[arg(long)]
    bots_csv: Option<PathBuf>,
    /// Куда записать показатели моды на телефон, одна строка на seed
    #[arg(long)]
    trends_csv: Option<PathBuf>,
    /// Куда записать, кто что покупал и сколько мастеров это сделали, за каждый год
    #[arg(long)]
    quality_csv: Option<PathBuf>,
    /// Куда записать, откуда деньги у богатейшей десятой части и на что она их тратит, за каждый год
    #[arg(long)]
    wealth_csv: Option<PathBuf>,
    /// Куда записать, как живут сёла и торговцы, за каждый год
    #[arg(long)]
    trade_csv: Option<PathBuf>,
    /// Куда записать, как живут фирмы, работники и безработные, за каждый год
    #[arg(long)]
    firms_csv: Option<PathBuf>,
    /// Куда записать каждый наём: продажи до и после, сколько работник пробыл и почему ушёл. Сводку печатает сразу
    #[arg(long)]
    hires_csv: Option<PathBuf>,
    /// Проверить критерии готовности этапа 3а.2. Код выхода 1, если не выполнен хотя бы один, кроме 10: он для справки
    #[arg(long)]
    check: bool,
}

pub struct Run {
    pub seed: u32,
    pub history: Vec<Stats>,
    /// Сколько дней после старта товар не проверяют: профессии и цены ещё складываются.
    pub warmup: [u32; Good::COUNT],
    /// Самый долгий простой профессии, который застал дни после прогрева, вместе с его началом до них.
    pub longest_empty: [u32; Good::COUNT],
    /// Данные ботов по годам, если их просили.
    pub bot_years: Vec<BotYear>,
    pub trend: Trend,
    /// На сколько больше неопытных зарабатывают опытные в той же профессии, в день. `None` – опыта в мире нет.
    pub skill_gap: Option<f64>,
    /// Покупки по годам: что берут богатые и бедные.
    pub quality_years: Vec<QualityYear>,
    /// Самая низкая рыночная цена дня с тех пор, как товар появился.
    pub lowest_price: [f64; Good::COUNT],
    /// Болезни, опыт и уровень жизни по годам.
    pub care_years: Vec<CareYear>,
    /// Сёла и торговцы по годам.
    pub trade_years: Vec<TradeYear>,
    /// Фирмы, работники и безработные по годам.
    pub firm_years: Vec<FirmYear>,
    /// Все наймы.
    pub hires: Vec<HireRecord>,
    /// Почему замирают деньги: год и показатели, если их просили.
    pub idle_years: Vec<(u32, Vec<(String, f64)>)>,
    /// Самая большая доля ботов в одной профессии после 5-го года, какая это профессия и в какой день.
    pub crowding: Option<(f64, Good, u32)>,
    /// Доходы и траты богатейшей десятой части и остальных по годам, если их просили.
    pub wealth_years: Vec<[GroupYear; wealth::GROUPS.len()]>,
    /// Кому достаются траты богатейшей десятой части, по годам.
    pub rich_sellers: Vec<RichSellers>,
    fingerprint: u64,
}

/// Какие подробности о ботах собирать: они замедляют прогон.
#[derive(Clone, Copy, Default)]
struct Details {
    bots: bool,
    wealth: bool,
    /// Почему у бота нет телефона и что останавливает траты.
    reasons: bool,
}

/// Бот в конце года.
pub struct BotYear {
    pub year: u32,
    pub bot: usize,
    /// День первой смены профессии.
    pub first_move: Option<u32>,
    /// День первой покупки телефона.
    pub first_phone: Option<u32>,
    pub view: BotView,
    /// Средний дневной доход за год.
    pub income: f64,
    /// Сделано за год в профессии, которая у бота сейчас. У артиста – проданные билеты.
    pub output: f64,
    /// Уроков взято и болезней за год: сняли врачи, прошло само, потеряно рабочих дней.
    pub lessons: f64,
    pub cured: f64,
    pub rested: f64,
    pub lost_days: f64,
    /// Дней за год бот работал на других, искал работу и голодал.
    pub hired_days: u32,
    pub jobless_days: u32,
    pub hungry_days: u32,
    /// Потрачено за год на себя, без инструментов.
    pub spent: f64,
    /// Есть ли у бота всё, чего он хочет.
    pub is_content: bool,
    /// Деньги, с которых бот начинал.
    pub start_money: Money,
}

/// Следит за каждым ботом отдельно.
struct BotDiary {
    start: Vec<Good>,
    start_money: Vec<Money>,
    first_move: Vec<Option<u32>>,
    income: Vec<f64>,
    output: Vec<(Good, f64)>,
    /// Уроки, снятое врачом, прошедшее само, потерянные дни.
    care: Vec<[f64; 4]>,
    /// Дни по найму, без работы и голодные.
    days: Vec<[u32; 3]>,
    spent: Vec<f64>,
    years: Vec<BotYear>,
}

impl BotDiary {
    fn new(world: &World) -> Self {
        let start = world.bot_professions().to_vec();
        let count = start.len();
        Self {
            output: start.iter().map(|&good| (good, 0.0)).collect(),
            start,
            start_money: world.bot_money(),
            first_move: vec![None; count],
            income: vec![0.0; count],
            care: vec![[0.0; 4]; count],
            days: vec![[0; 3]; count],
            spent: vec![0.0; count],
            years: Vec::new(),
        }
    }

    fn record(&mut self, world: &World, trend: &TrendDiary) {
        let day = world.day();
        for lesson in world.purchases().iter().filter(|purchase| purchase.good == Good::Lessons) {
            self.care[lesson.buyer][0] += lesson.qty as f64 / 1000.0;
        }
        for purchase in world.purchases().iter().filter(|purchase| purchase.good != Good::Tools) {
            self.spent[purchase.buyer] += purchase.cost as f64;
        }
        for bot in 0..self.start.len() {
            let today = [world.employer(bot).is_some(), world.is_jobless(bot), world.is_hungry(bot)];
            for (days, today) in self.days[bot].iter_mut().zip(today) {
                *days += u32::from(today);
            }
            let recovery = world.recovery(bot);
            let care = &mut self.care[bot];
            care[1] += recovery.cured;
            care[2] += recovery.rested;
            care[3] += recovery.illness * world.config().medicine.lost_output;
            let view = world.bot(bot);
            if self.first_move[bot].is_none() && view.profession != self.start[bot] {
                self.first_move[bot] = Some(day);
            }
            self.income[bot] += view.income_today;
            let output = &mut self.output[bot];
            if output.0 != view.profession {
                *output = (view.profession, 0.0);
            }
            output.1 += view.output_today;
            if day.is_multiple_of(DAYS_PER_YEAR) {
                let income = std::mem::take(&mut self.income[bot]) / f64::from(DAYS_PER_YEAR);
                let output = std::mem::take(&mut self.output[bot].1);
                let year = day / DAYS_PER_YEAR;
                let (first_move, first_phone) = (self.first_move[bot], trend.first_phone(bot));
                let start_money = self.start_money[bot];
                let [hired_days, jobless_days, hungry_days] = std::mem::take(&mut self.days[bot]);
                let spent = std::mem::take(&mut self.spent[bot]);
                let [lessons, cured, rested, lost_days] = std::mem::take(&mut self.care[bot]);
                self.years.push(BotYear {
                    year,
                    bot,
                    first_move,
                    first_phone,
                    view,
                    income,
                    output,
                    lessons,
                    cured,
                    rested,
                    lost_days,
                    hired_days,
                    jobless_days,
                    hungry_days,
                    spent,
                    is_content: world.hold(bot) == Hold::Ceiling,
                    start_money,
                });
            }
        }
    }
}

/// Сколько дней подряд профессии пустуют.
struct EmptyStreaks {
    warmup: [u32; Good::COUNT],
    current: [u32; Good::COUNT],
    longest: [u32; Good::COUNT],
}

impl EmptyStreaks {
    fn new(warmup: [u32; Good::COUNT]) -> Self {
        Self { warmup, current: Default::default(), longest: Default::default() }
    }

    fn record(&mut self, day: u32, workers: [u32; Good::COUNT]) {
        for (i, workers) in workers.into_iter().enumerate() {
            self.current[i] = if workers == 0 { self.current[i] + 1 } else { 0 };
            // Простой, начавшийся в прогреве, считается целиком, а закончившийся в нём – нет.
            if day > self.warmup[i] {
                self.longest[i] = self.longest[i].max(self.current[i]);
            }
        }
    }
}

type AnyError = Box<dyn Error + Send + Sync>;

fn main() -> Result<ExitCode, AnyError> {
    let args = Args::parse();
    let text =
        std::fs::read_to_string(&args.config).map_err(|e| format!("{}: {e}", args.config.display()))?;
    let config = WorldConfig::from_toml(&text)?;
    if args.check && args.years < 2 {
        return Err("для проверки нужно хотя бы 2 года: первый – прогрев".into());
    }
    let days = args.years.checked_mul(DAYS_PER_YEAR).ok_or("слишком много лет")?;
    let seeds = args.seeds.unwrap_or(if args.check { check::PLAN_SEEDS } else { 1 });
    let end = config.seed.checked_add(seeds).ok_or("слишком большой seed")?;

    // Скорость меряем до серии: параллельные прогоны мешают друг другу.
    let single_run = if args.check {
        let measure = || {
            let started = Instant::now();
            let _ = run(config.clone(), days, Details::default());
            started.elapsed()
        };
        (0..SPEED_RUNS).map(|_| measure()).min()
    } else {
        None
    };

    let details = Details {
        bots: args.bots_csv.is_some(),
        wealth: args.wealth_csv.is_some(),
        reasons: args.quality_csv.is_some(),
    };
    let started = Instant::now();
    let results: Vec<Result<Run, String>> = (config.seed..end)
        .into_par_iter()
        .map(|seed| run(WorldConfig { seed, ..config.clone() }, days, details))
        .collect();
    for run in results.iter().flatten() {
        let last = run.history.last().expect("есть хотя бы нулевой день");
        println!(
            "seed {:>4}  день {}  денег {}  Джини {:.3}  у богатых 10% {:.0}%  голодных {:.1}%  отпечаток {:016x}",
            run.seed,
            last.day,
            last.money_supply,
            last.money_gini,
            last.top10_money_share * 100.0,
            last.hungry_share * 100.0,
            run.fingerprint
        );
    }
    println!("Готово за {:.2?}", started.elapsed());

    if let Some(path) = &args.csv {
        table::write_csv(path, results.iter().flatten())?;
        println!("Показатели: {}", path.display());
    }
    if let Some(path) = &args.trends_csv {
        table::write_trends_csv(path, results.iter().flatten())?;
        println!("Мода на телефон: {}", path.display());
    }
    if let Some(path) = &args.quality_csv {
        table::write_quality_csv(path, results.iter().flatten())?;
        println!("Качество по годам: {}", path.display());
    }
    if let Some(path) = &args.trade_csv {
        table::write_trade_csv(path, results.iter().flatten())?;
        println!("Сёла и торговцы по годам: {}", path.display());
    }
    if let Some(path) = &args.firms_csv {
        table::write_firms_csv(path, results.iter().flatten())?;
        println!("Фирмы и работники по годам: {}", path.display());
    }
    if let Some(path) = &args.hires_csv {
        table::write_hires_csv(path, results.iter().flatten())?;
        let hires: Vec<_> = results.iter().flatten().map(|run| (run.hires.as_slice(), days)).collect();
        hires::summary(&hires).iter().for_each(|line| println!("{line}"));
        println!("Наймы: {}", path.display());
    }
    if let Some(path) = &args.bots_csv {
        table::write_bots_csv(path, results.iter().flatten())?;
        println!("Боты по годам: {}", path.display());
    }
    if let Some(path) = &args.wealth_csv {
        table::write_wealth_csv(path, results.iter().flatten())?;
        println!("Богатые и остальные по годам: {}", path.display());
    }
    if let Some(single_run) = single_run {
        if seeds != check::PLAN_SEEDS || args.years != check::PLAN_YEARS || config.population != 1000 {
            println!("Внимание: план требует 20 seed, 10 лет и 1000 ботов, этот запуск отличается.");
        }
        // Те же миры без зависти: только до дня, когда сравниваем моду.
        let calm_days = days.min(config.phones.available_from - 1 + trend::TREND_DAYS);
        let calm = |seed| {
            let mut config = WorldConfig { seed, ..config.clone() };
            config.switches.envy = false;
            run(config, calm_days, Details::default()).map(|run| run.trend)
        };
        let calm: Vec<Result<Trend, String>> = (config.seed..end).into_par_iter().map(calm).collect();
        // И те же миры без развития мастеров: с ними сравниваем выпуск.
        let plain = |seed| {
            let mut config = WorldConfig { seed, ..config.clone() };
            let switches = &mut config.switches;
            (switches.skill, switches.machines, switches.reach) = (false, false, false);
            run(config, days, Details::default())
        };
        let plain: Vec<Result<Run, String>> = (config.seed..end).into_par_iter().map(plain).collect();
        let mut criteria = check::evaluate(&results, single_run);
        criteria.extend(check::evaluate_trend(&results, &calm));
        criteria.extend(check::evaluate_growth(&results, &plain));
        // И те же миры, где все вещи простые: с ними сравниваем оборот денег.
        let simple = |seed| {
            let mut config = WorldConfig { seed, ..config.clone() };
            config.switches.quality = false;
            run(config, days, Details::default())
        };
        let simple: Vec<Result<Run, String>> = (config.seed..end).into_par_iter().map(simple).collect();
        criteria.extend(check::evaluate_quality(&results, &simple));
        // И те же миры за 30 лет: не упрутся ли цены в наименьшую единицу.
        let long = |seed| {
            run(WorldConfig { seed, ..config.clone() }, check::LONG_YEARS * DAYS_PER_YEAR, Details::default())
        };
        let long: Vec<Result<Run, String>> = (config.seed..end).into_par_iter().map(long).collect();
        criteria.extend(check::evaluate_money(&results, &long));
        // И те же миры без домов и мебели.
        let homeless = |seed| {
            let mut config = WorldConfig { seed, ..config.clone() };
            (config.switches.housing, config.switches.furniture) = (false, false);
            run(config, days, Details::default())
        };
        let homeless: Vec<Result<Run, String>> = (config.seed..end).into_par_iter().map(homeless).collect();
        criteria.extend(check::evaluate_home(&results, &homeless));
        // И те же миры без уроков: с ними сравниваем опыт.
        let unschooled = |seed| {
            let mut config = WorldConfig { seed, ..config.clone() };
            config.switches.lessons = false;
            run(config, days, Details::default())
        };
        let unschooled: Vec<Result<Run, String>> =
            (config.seed..end).into_par_iter().map(unschooled).collect();
        criteria.extend(check::evaluate_care(&results, &unschooled, &long));
        // И те же миры без торговцев: с ними сравниваем цены в сёлах и покупки.
        let idle = |seed| {
            let mut config = WorldConfig { seed, ..config.clone() };
            config.switches.traders = false;
            run(config, days, Details::default())
        };
        let idle: Vec<Result<Run, String>> = (config.seed..end).into_par_iter().map(idle).collect();
        criteria.extend(check::evaluate_trade(&results, &idle));
        // И те же миры без фирм: с ними сравниваем покупки.
        let solo = |days: u32| -> Vec<Result<Run, String>> {
            let live = |seed| {
                let mut config = WorldConfig { seed, ..config.clone() };
                config.switches.firms = false;
                run(config, days, Details::default())
            };
            (config.seed..end).into_par_iter().map(live).collect()
        };
        let (solo, long_solo) = (solo(days), solo(check::LONG_YEARS * DAYS_PER_YEAR));
        criteria.extend(check::evaluate_firms(&results, &solo));
        criteria.extend(check::evaluate_division(&results, &solo, &long, &long_solo));
        check::print(&criteria);
        let details = check::trend_details(&results, &calm).into_iter();
        for line in details
            .chain(check::growth_details(&results, &plain))
            .chain(check::quality_details(&results, &simple))
            .chain(check::care_details(&results, &long))
            .chain(check::trade_details(&results, &idle))
            .chain(check::firm_details(&results))
        {
            println!("дополнительно: {line}");
        }
        for warning in check::price_floor_warnings(results.iter().flatten()) {
            println!("{warning}");
        }
        let passed = criteria.iter().all(|criterion| criterion.passed || criterion.for_reference);
        return Ok(if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    match results.into_iter().find_map(Result::err) {
        Some(error) => Err(error.into()),
        None => Ok(ExitCode::SUCCESS),
    }
}

fn run(config: WorldConfig, days: u32, details: Details) -> Result<Run, String> {
    let seed = config.seed;
    let mut warmup = [WARMUP_DAYS; Good::COUNT];
    warmup[Good::Phones as usize] = config.phones.available_from - 1 + PHONE_WAVE_DAYS;
    let mut world = World::new(config).map_err(|e| e.to_string())?;
    let mut history = vec![world.stats()];
    let mut empty = EmptyStreaks::new(warmup);
    let mut diary = details.bots.then(|| BotDiary::new(&world));
    let mut wealth = details.wealth.then(|| WealthDiary::new(&world));
    let mut trend = TrendDiary::new(&world);
    let mut skill = SkillDiary::new(days);
    let mut quality = QualityDiary::new(details.reasons);
    let mut care = CareDiary::default();
    let mut trade = TradeDiary::default();
    let mut firms = FirmDiary::default();
    let mut hires = HireDiary::default();
    let mut idle = details.reasons.then(IdleDiary::default);
    let mut lowest_price = [f64::INFINITY; Good::COUNT];
    for _ in 0..days {
        world.step().map_err(|e| format!("seed {seed}, день {}: {e}", world.day()))?;
        empty.record(world.day(), world.workers());
        trend.record(&world);
        quality.record(&world);
        care.record(&world);
        trade.record(&world);
        firms.record(&world);
        hires.record(&world);
        if let Some(idle) = &mut idle {
            idle.record(&world);
        }
        for good in Good::ALL {
            let lowest = &mut lowest_price[good as usize];
            *lowest = lowest.min(world.market_price(good));
        }
        if let Some(diary) = &mut diary {
            diary.record(&world, &trend);
        }
        if let Some(wealth) = &mut wealth {
            wealth.record(&world);
        }
        if world.day().is_multiple_of(DAYS_PER_MONTH) {
            history.push(world.stats());
            skill.record(&world);
        }
    }
    let (wealth_years, rich_sellers) = wealth.map(|diary| (diary.years, diary.sellers)).unwrap_or_default();
    let (care_years, crowding) = care.finish();
    let bot_years = diary.map_or(Vec::new(), |diary| diary.years);
    Ok(Run {
        seed,
        history,
        warmup,
        longest_empty: empty.longest,
        bot_years,
        trend: trend.finish(&world),
        skill_gap: skill.finish(),
        quality_years: quality.finish(),
        lowest_price,
        care_years,
        crowding,
        trade_years: trade.finish(),
        firm_years: firms.finish(),
        hires: hires.finish(),
        idle_years: idle.map_or(Vec::new(), IdleDiary::finish),
        wealth_years,
        rich_sellers,
        fingerprint: world.fingerprint(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bot_diary_covers_every_year_and_notices_moves() {
        let config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        let run = run(config, 2 * DAYS_PER_YEAR, Details { bots: true, ..Details::default() }).unwrap();
        assert_eq!(run.bot_years.len(), 2000);
        for year in &run.bot_years {
            let farmer = year.view.profession == Good::Food;
            assert!(farmer || year.first_move.is_some_and(|day| day <= year.year * DAYS_PER_YEAR));
        }
        // Доход по ботам и по группам – одни и те же деньги.
        let by_bots: f64 = run.bot_years.iter().filter(|year| year.year == 2).map(|year| year.income).sum();
        let groups = run.history[13..].iter().flat_map(|month| month.resolve_groups);
        let by_groups: f64 = groups.map(|group| group.income * f64::from(group.bots) / 12.0).sum();
        assert!((by_bots / by_groups - 1.0).abs() < 1e-9, "{by_bots} и {by_groups}");
    }

    fn longest_food_gap(empty_days: std::ops::RangeInclusive<u32>) -> u32 {
        let mut streaks = EmptyStreaks::new([WARMUP_DAYS; Good::COUNT]);
        for day in 1..=2 * WARMUP_DAYS {
            let mut workers = [1; Good::COUNT];
            workers[0] = u32::from(!empty_days.contains(&day));
            streaks.record(day, workers);
        }
        assert!(streaks.longest[1..].iter().all(|&days| days == 0));
        streaks.longest[0]
    }

    #[test]
    fn empty_streak_that_began_in_warmup_counts_in_full() {
        assert_eq!(longest_food_gap(WARMUP_DAYS - 80..=WARMUP_DAYS + 20), 101);
        assert_eq!(longest_food_gap(WARMUP_DAYS - 80..=WARMUP_DAYS), 0, "закончился в прогреве");
        assert_eq!(longest_food_gap(WARMUP_DAYS + 1..=WARMUP_DAYS + 5), 5);
    }
}
