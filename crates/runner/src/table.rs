//! Таблица показателей: одна строка на seed и месяц.

use std::path::Path;

use economy_core::{Good, PriceSpread, Stats, TRAIT_GROUPS};

use crate::{AnyError, BotYear, Run};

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

/// Одна строка на seed, год и бота.
pub fn write_bots_csv<'a>(path: &Path, runs: impl Iterator<Item = &'a Run>) -> Result<(), AnyError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record([
        "seed",
        "year",
        "bot",
        "resolve",
        "ambition",
        "first_move",
        "profession",
        "money",
        "income",
    ])?;
    for run in runs {
        for BotYear { year, bot, first_move, view, income } in &run.bot_years {
            writer.write_record([
                run.seed.to_string(),
                year.to_string(),
                bot.to_string(),
                view.resolve.to_string(),
                view.ambition.to_string(),
                first_move.map_or(String::new(), |day| day.to_string()),
                view.profession.key().to_string(),
                view.money.to_string(),
                income.to_string(),
            ])?;
        }
    }
    writer.flush()?;
    Ok(())
}

fn header() -> Vec<String> {
    let common = [
        "seed",
        "day",
        "money_supply",
        "money_gini",
        "top10_money_share",
        "hungry_share",
        "foraged_food",
        "phone_owners",
    ];
    let mut names = common.map(String::from).to_vec();
    for good in Good::ALL {
        for column in
            ["price", "asked_low", "asked_median", "asked_high", "output", "sales", "workers", "trainees"]
        {
            names.push(format!("{}_{column}", good.key()));
        }
    }
    // Группа 1 – самые нерешительные или скромные, 5 – самые решительные или амбициозные.
    for name in ["resolve", "ambition"] {
        for group in 1..=TRAIT_GROUPS {
            for column in ["bots", "money", "income", "satisfaction", "pleasure", "career_changes"] {
                names.push(format!("{name}{group}_{column}"));
            }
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
        stats.phone_owners.to_string(),
    ];
    for good in &stats.goods {
        // Пустая ячейка – товара ещё нет или его пока никто не делает.
        values.push(good.price.map_or(String::new(), |price| price.to_string()));
        let asked = |pick: fn(PriceSpread) -> f64| good.asked.map_or(String::new(), |p| pick(p).to_string());
        values.extend([asked(|p| p.low), asked(|p| p.median), asked(|p| p.high)]);
        values.extend([good.output, good.sales].map(|value| value.to_string()));
        values.extend([good.workers, good.trainees].map(|value| value.to_string()));
    }
    for group in stats.resolve_groups.iter().chain(&stats.ambition_groups) {
        values.push(group.bots.to_string());
        values.extend(
            [group.money, group.income, group.satisfaction, group.pleasure].map(|value| value.to_string()),
        );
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
