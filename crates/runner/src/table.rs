//! Таблица показателей: одна строка на seed и месяц.

use std::path::Path;

use economy_core::{Good, RESOLVE_GROUPS, Stats};

use crate::{AnyError, Run};

pub fn write_csv<'a>(path: &Path, runs: impl Iterator<Item = &'a Run>) -> Result<(), AnyError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(header())?;
    for run in runs {
        for stats in &run.history {
            writer.write_record(row(run.seed, stats))?;
        }
    }
    writer.flush()?;
    Ok(())
}

fn header() -> Vec<String> {
    let common =
        ["seed", "day", "money_supply", "money_gini", "top10_money_share", "hungry_share", "foraged_food"];
    let mut names = common.map(String::from).to_vec();
    for good in Good::ALL {
        for column in ["price", "output", "sales", "workers", "trainees"] {
            names.push(format!("{}_{column}", good.key()));
        }
    }
    // resolve1 – самые нерешительные, resolve5 – самые решительные.
    for group in 1..=RESOLVE_GROUPS {
        for column in ["bots", "money", "income", "satisfaction", "career_changes"] {
            names.push(format!("resolve{group}_{column}"));
        }
    }
    names
}

fn row(seed: u32, stats: &Stats) -> Vec<String> {
    let mut values = vec![
        seed.to_string(),
        stats.day.to_string(),
        stats.money_supply.to_string(),
        stats.money_gini.to_string(),
        stats.top10_money_share.to_string(),
        stats.hungry_share.to_string(),
        stats.foraged_food.to_string(),
    ];
    for good in &stats.goods {
        values.extend([good.price, good.output, good.sales].map(|value| value.to_string()));
        values.extend([good.workers, good.trainees].map(|value| value.to_string()));
    }
    for group in &stats.resolve_groups {
        values.push(group.bots.to_string());
        values.extend([group.money, group.income, group.satisfaction].map(|value| value.to_string()));
        values.push(group.career_changes.to_string());
    }
    values
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_matches_row() {
        assert_eq!(header().len(), row(1, &Stats::default()).len());
    }
}
