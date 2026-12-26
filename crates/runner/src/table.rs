//! Таблица показателей: одна строка на seed и месяц.

use std::path::Path;

use economy_core::{Good, PriceSpread, QualityStats, Stats, TRAIT_GROUPS};

use crate::wealth::GROUPS;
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
        "envy",
        "first_move",
        "first_phone",
        "profession",
        "money",
        "income",
        "output",
        "start_money",
        "talent",
        "skill",
        "machines",
        "reach",
        "career_changes",
        "quality",
        "show_every",
        "phone_quality",
        "home",
        "furniture",
        "furniture_quality",
    ])?;
    for run in runs {
        for BotYear { year, bot, first_move, first_phone, view, income, output, start_money } in
            &run.bot_years
        {
            writer.write_record([
                run.seed.to_string(),
                year.to_string(),
                bot.to_string(),
                view.resolve.to_string(),
                view.ambition.to_string(),
                view.envy.to_string(),
                optional(*first_move),
                optional(*first_phone),
                view.profession.key().to_string(),
                view.money.to_string(),
                income.to_string(),
                output.to_string(),
                start_money.to_string(),
                view.talent.to_string(),
                view.skill.to_string(),
                view.machines.to_string(),
                view.reach.to_string(),
                view.career_changes.to_string(),
                view.quality.to_string(),
                view.show_every.to_string(),
                view.phone_quality.to_string(),
                view.home.to_string(),
                view.furniture.to_string(),
                view.furniture_quality.to_string(),
            ])?;
        }
    }
    writer.flush()?;
    Ok(())
}

/// Одна строка на seed. Пустые ячейки – телефонов не покупали или прогон кончился раньше проверки.
pub fn write_trends_csv<'a>(path: &Path, runs: impl Iterator<Item = &'a Run>) -> Result<(), AnyError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record([
        "seed",
        "buyers",
        "leaders_ambition",
        "leaders_resolve",
        "leaders_envy",
        "owners",
        "envious_owners",
        "calm_owners",
        "near",
        "far",
        "near_180",
        "circle_6",
        "circle_12",
    ])?;
    for run in runs {
        let mut row = vec![run.seed.to_string(), run.trend.buyers.to_string()];
        let leaders = run.trend.leaders.map(|first| [first.ambition, first.resolve, first.envy]);
        row.extend((0..3).map(|i| optional(leaders.map(|values| values[i]))));
        let spread = run.trend.spread;
        let spread = spread.map(|s| [s.owners, s.envious_owners, s.calm_owners, s.near, s.far, s.near_long]);
        row.extend((0..6).map(|i| optional(spread.map(|values| values[i]))));
        row.extend(run.trend.circles.map(optional));
        writer.write_record(row)?;
    }
    writer.flush()?;
    Ok(())
}

/// Сводка по качеству за каждый год: строка на seed, год и показатель.
pub fn write_quality_csv<'a>(path: &Path, runs: impl Iterator<Item = &'a Run>) -> Result<(), AnyError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["seed", "year", "name", "value"])?;
    for run in runs {
        for (year, measures) in (1..).zip(&run.quality_years) {
            for (name, value) in measures.named() {
                writer.write_record([
                    run.seed.to_string(),
                    u32::to_string(&year),
                    name,
                    value.to_string(),
                ])?;
            }
        }
    }
    writer.flush()?;
    Ok(())
}

/// Богатейшая десятая часть и остальные: строка на seed, год, группу и показатель.
pub fn write_wealth_csv<'a>(path: &Path, runs: impl Iterator<Item = &'a Run>) -> Result<(), AnyError> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut writer = csv::Writer::from_path(path)?;
    writer.write_record(["seed", "year", "group", "name", "value"])?;
    for run in runs {
        for (year, (groups, sellers)) in (1..).zip(run.wealth_years.iter().zip(&run.rich_sellers)) {
            let rows = GROUPS.iter().zip(groups).map(|(group, measures)| (group, measures.named()));
            for (group, rows) in rows.chain([(&GROUPS[0], sellers.named())]) {
                for (name, value) in rows {
                    writer.write_record([
                        &run.seed.to_string(),
                        &u32::to_string(&year),
                        *group,
                        &name,
                        &value.to_string(),
                    ])?;
                }
            }
        }
    }
    writer.flush()?;
    Ok(())
}

fn optional(value: Option<impl ToString>) -> String {
    value.map_or(String::new(), |value| value.to_string())
}

const GOOD_COLUMNS: [&str; 17] = [
    "price",
    "asked_low",
    "asked_median",
    "asked_high",
    "output",
    "sales",
    "workers",
    "trainees",
    "main_makers",
    "machines",
    "skill",
    "reach",
    "quality",
    "simple_quality",
    "simple_price",
    "fine_quality",
    "fine_price",
];

/// Показатели группы ботов с похожим характером.
const GROUP_COLUMNS: [&str; 10] = [
    "bots",
    "money",
    "income",
    "satisfaction",
    "pleasure",
    "connection",
    "status",
    "hungry_share",
    "phone_owners",
    "career_changes",
];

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
        "phone_known",
        "largest_hall",
        "largest_audience",
        "turnover",
        "phones_replaced",
    ];
    let mut names = common.map(String::from).to_vec();
    for good in Good::ALL {
        for column in GOOD_COLUMNS {
            names.push(format!("{}_{column}", good.key()));
        }
    }
    // В группе 1 черта слабее всего, в группе 5 – сильнее всего.
    for name in ["resolve", "ambition", "envy"] {
        for group in 1..=TRAIT_GROUPS {
            for column in GROUP_COLUMNS {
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
        stats.phone_known.to_string(),
        stats.largest_hall.to_string(),
        stats.largest_audience.to_string(),
        stats.turnover.to_string(),
        stats.phones_replaced.to_string(),
    ];
    for good in &stats.goods {
        // Пустая ячейка – товара ещё нет или его пока никто не делает.
        values.push(optional(good.price));
        let asked = |pick: fn(PriceSpread) -> f64| optional(good.asked.map(pick));
        values.extend([asked(|p| p.low), asked(|p| p.median), asked(|p| p.high)]);
        values.extend([good.output, good.sales].map(|value| value.to_string()));
        values.extend(
            [good.workers, good.trainees, good.main_makers, good.machines].map(|value| value.to_string()),
        );
        values.extend([good.skill, good.reach].map(|value| value.to_string()));
        let quality = |pick: fn(QualityStats) -> f64| optional(good.quality.map(pick));
        values.push(quality(|q| q.mean));
        values.extend([quality(|q| q.simple.quality), quality(|q| q.simple.price)]);
        values.extend([quality(|q| q.fine.quality), quality(|q| q.fine.price)]);
    }
    for group in stats.resolve_groups.iter().chain(&stats.ambition_groups).chain(&stats.envy_groups) {
        let cells: [String; GROUP_COLUMNS.len()] = [
            group.bots.to_string(),
            group.money.to_string(),
            group.income.to_string(),
            group.satisfaction.to_string(),
            group.pleasure.to_string(),
            group.connection.to_string(),
            group.status.to_string(),
            group.hungry_share.to_string(),
            group.phone_owners.to_string(),
            group.career_changes.to_string(),
        ];
        values.extend(cells);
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
