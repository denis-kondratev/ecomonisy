//! Консоль: серия прогонов с разными seed и выгрузка показателей в CSV.

use std::error::Error;
use std::path::{Path, PathBuf};
use std::time::Instant;

use clap::Parser;
use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Stats, World, WorldConfig};
use rayon::prelude::*;

#[derive(Parser)]
#[command(name = "economy", about = "Прогон симуляции без графики")]
struct Args {
    /// Файл с параметрами мира
    #[arg(long, default_value = "configs/default.toml")]
    config: PathBuf,
    /// Сколько лет прожить
    #[arg(long, default_value_t = 10)]
    years: u32,
    /// Число прогонов: seed из файла и следующие за ним
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..))]
    seeds: u32,
    /// Куда записать показатели за каждый месяц
    #[arg(long)]
    csv: Option<PathBuf>,
}

struct Run {
    seed: u32,
    history: Vec<Stats>,
    fingerprint: u64,
}

type AnyError = Box<dyn Error + Send + Sync>;

fn main() -> Result<(), AnyError> {
    let args = Args::parse();
    let text =
        std::fs::read_to_string(&args.config).map_err(|e| format!("{}: {e}", args.config.display()))?;
    let config = WorldConfig::from_toml(&text)?;
    let days = args.years.checked_mul(DAYS_PER_YEAR).ok_or("слишком много лет")?;
    let end = config.seed.checked_add(args.seeds).ok_or("слишком большой seed")?;

    let started = Instant::now();
    let runs = (config.seed..end)
        .into_par_iter()
        .map(|seed| run(WorldConfig { seed, ..config.clone() }, days))
        .collect::<Result<Vec<_>, _>>()?;

    for run in &runs {
        let last = run.history.last().expect("есть хотя бы нулевой день");
        println!(
            "seed {:>4}  день {}  денег {}  Джини {:.3}  отпечаток {:016x}",
            run.seed, last.day, last.money_supply, last.money_gini, run.fingerprint
        );
    }
    println!("Готово за {:.2?}", started.elapsed());

    if let Some(path) = &args.csv {
        write_csv(path, &runs)?;
        println!("Показатели: {}", path.display());
    }
    Ok(())
}

fn run(config: WorldConfig, days: u32) -> Result<Run, AnyError> {
    let seed = config.seed;
    let mut world = World::new(config)?;
    let mut history = vec![world.stats()];
    for _ in 0..days {
        world.step().map_err(|e| format!("seed {seed}, день {}: {e}", world.day()))?;
        if world.day().is_multiple_of(DAYS_PER_MONTH) {
            history.push(world.stats());
        }
    }
    Ok(Run { seed, history, fingerprint: world.fingerprint() })
}

fn write_csv(path: &Path, runs: &[Run]) -> Result<(), AnyError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["seed", "day", "money_supply", "money_gini"])?;
    for run in runs {
        for s in &run.history {
            writer.write_record([
                run.seed.to_string(),
                s.day.to_string(),
                s.money_supply.to_string(),
                s.money_gini.to_string(),
            ])?;
        }
    }
    writer.flush()?;
    Ok(())
}
