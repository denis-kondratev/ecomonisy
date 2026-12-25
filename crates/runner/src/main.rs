//! Консоль: серия прогонов с разными seed, выгрузка показателей в CSV и проверка критериев этапа.

mod check;
mod table;

use std::error::Error;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use clap::Parser;
use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Stats, World, WorldConfig};
use rayon::prelude::*;

/// Первый год – прогрев, в критериях не участвует.
const WARMUP_DAYS: u32 = DAYS_PER_YEAR;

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
    /// Проверить критерии готовности этапа 1. Код выхода 1, если хотя бы один не выполнен
    #[arg(long)]
    check: bool,
}

pub struct Run {
    pub seed: u32,
    pub history: Vec<Stats>,
    /// Сколько дней подряд после прогрева профессия пустовала дольше всего.
    pub longest_empty: [u32; Good::COUNT],
    fingerprint: u64,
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
        let started = Instant::now();
        let _ = run(config.clone(), days);
        Some(started.elapsed())
    } else {
        None
    };

    let started = Instant::now();
    let results: Vec<Result<Run, String>> = (config.seed..end)
        .into_par_iter()
        .map(|seed| run(WorldConfig { seed, ..config.clone() }, days))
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
    if let Some(single_run) = single_run {
        if seeds != check::PLAN_SEEDS || args.years != check::PLAN_YEARS || config.population != 1000 {
            println!("Внимание: план требует 20 seed, 10 лет и 1000 ботов, этот запуск отличается.");
        }
        let criteria = check::evaluate(&results, single_run);
        check::print(&criteria);
        let passed = criteria.iter().all(|criterion| criterion.passed);
        return Ok(if passed { ExitCode::SUCCESS } else { ExitCode::FAILURE });
    }
    match results.into_iter().find_map(Result::err) {
        Some(error) => Err(error.into()),
        None => Ok(ExitCode::SUCCESS),
    }
}

fn run(config: WorldConfig, days: u32) -> Result<Run, String> {
    let seed = config.seed;
    let mut world = World::new(config).map_err(|e| e.to_string())?;
    let mut history = vec![world.stats()];
    let (mut empty, mut longest_empty) = ([0; Good::COUNT], [0; Good::COUNT]);
    for _ in 0..days {
        world.step().map_err(|e| format!("seed {seed}, день {}: {e}", world.day()))?;
        if world.day() > WARMUP_DAYS {
            for (i, workers) in world.workers().into_iter().enumerate() {
                empty[i] = if workers == 0 { empty[i] + 1 } else { 0 };
                longest_empty[i] = longest_empty[i].max(empty[i]);
            }
        }
        if world.day().is_multiple_of(DAYS_PER_MONTH) {
            history.push(world.stats());
        }
    }
    Ok(Run { seed, history, longest_empty, fingerprint: world.fingerprint() })
}
