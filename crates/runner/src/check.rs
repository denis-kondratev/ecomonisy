//! Критерии готовности этапа 1 из `docs/plans/stage-1.md`. Пороги меняются только вместе с планом.

use std::time::Duration;

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Stats};

use crate::{Run, WARMUP_DAYS};

pub const PLAN_SEEDS: u32 = 20;
pub const PLAN_YEARS: u32 = 10;

const MIN_SALES_RATIO: f64 = 0.2;
const MIN_PRICE_RATIO: f64 = 1.0 / 5.0;
const MAX_PRICE_RATIO: f64 = 5.0;
const MAX_EMPTY_DAYS: u32 = 3 * DAYS_PER_MONTH;
const MAX_HUNGRY_SHARE: f64 = 0.05;
const MAX_DURATION: Duration = Duration::from_secs(5);

pub struct Criterion {
    name: &'static str,
    threshold: String,
    measured: String,
    pub passed: bool,
}

/// Каждый критерий должен выполняться на каждом seed, поэтому показываем худшее значение.
pub fn evaluate(results: &[Result<Run, String>], single_run: Duration) -> Vec<Criterion> {
    let runs: Vec<&Run> = results.iter().flatten().collect();
    let first_error = results.iter().find_map(|result| result.as_ref().err());
    let failures = results.len() - runs.len();

    let sales = worst(&runs, f64::min, |run, good| {
        ratios(run, |stats| stats.goods[good as usize].sales).fold(f64::INFINITY, f64::min)
    });
    let price = |stats: &Stats, good: Good| stats.goods[good as usize].price;
    let low = worst(&runs, f64::min, |run, good| {
        ratios(run, |stats| price(stats, good)).fold(f64::INFINITY, f64::min)
    });
    let high =
        worst(&runs, f64::max, |run, good| ratios(run, |stats| price(stats, good)).fold(0.0, f64::max));
    let empty = worst(&runs, f64::max, |run, good| f64::from(run.longest_empty[good as usize]));
    let hungry = runs.iter().map(|run| (hungry_share(run), run.seed)).max_by(|a, b| a.0.total_cmp(&b.0));

    vec![
        Criterion {
            name: "Деньги и товары сходятся каждый день",
            threshold: "0 сбоев".into(),
            measured: match first_error {
                Some(error) => format!("{failures} из {}, первый: {error}", results.len()),
                None => format!("0 из {} прогонов", results.len()),
            },
            passed: failures == 0,
        },
        Criterion {
            name: "Торговля не замирает: продажи за месяц к среднему за 2-й год",
            threshold: format!("≥ {MIN_SALES_RATIO:.2}"),
            measured: describe(&sales, |value| format!("{value:.2}")),
            passed: holds(&sales, |value| value >= MIN_SALES_RATIO),
        },
        Criterion {
            name: "Цены устойчивы: цена за месяц к средней за 2-й год",
            threshold: format!("от {MIN_PRICE_RATIO:.2} до {MAX_PRICE_RATIO:.2}"),
            measured: format!(
                "от {} до {}",
                describe(&low, |value| format!("{value:.2}")),
                describe(&high, |value| format!("{value:.2}"))
            ),
            passed: holds(&low, |value| value >= MIN_PRICE_RATIO)
                && holds(&high, |value| value <= MAX_PRICE_RATIO),
        },
        Criterion {
            name: "Профессии не пустуют: дней подряд без работников",
            threshold: format!("≤ {MAX_EMPTY_DAYS}"),
            measured: describe(&empty, |value| format!("{value}")),
            passed: holds(&empty, |value| value <= f64::from(MAX_EMPTY_DAYS)),
        },
        Criterion {
            name: "Голодных в среднем",
            threshold: format!("≤ {:.0}%", MAX_HUNGRY_SHARE * 100.0),
            measured: match hungry {
                Some((share, seed)) => format!("{:.2}% (seed {seed})", share * 100.0),
                None => NO_DATA.into(),
            },
            passed: hungry.is_some_and(|(share, _)| share <= MAX_HUNGRY_SHARE),
        },
        Criterion {
            name: "Скорость одного прогона",
            threshold: format!("< {} с", MAX_DURATION.as_secs()),
            measured: format!("{:.2} с", single_run.as_secs_f64()),
            passed: single_run < MAX_DURATION && failures == 0,
        },
    ]
}

pub fn print(criteria: &[Criterion]) {
    println!("\nКритерии готовности этапа 1, худшее значение по всем seed:");
    for (number, criterion) in (1..).zip(criteria) {
        println!(
            "{}  {number}. {}: {} (порог {})",
            if criterion.passed { "да " } else { "НЕТ" },
            criterion.name,
            criterion.measured,
            criterion.threshold
        );
    }
    let passed = criteria.iter().filter(|criterion| criterion.passed).count();
    println!("Выполнено {passed} из {}", criteria.len());
}

const NO_DATA: &str = "нет данных";

/// Значение и где оно получено.
type Worst = Option<(f64, u32, Good)>;

fn worst(runs: &[&Run], pick: fn(f64, f64) -> f64, measure: impl Fn(&Run, Good) -> f64) -> Worst {
    let mut result: Worst = None;
    for run in runs {
        for good in Good::ALL {
            let value = measure(run, good);
            if result.is_none_or(|(current, ..)| value != current && pick(current, value) == value) {
                result = Some((value, run.seed, good));
            }
        }
    }
    result
}

fn holds(worst: &Worst, condition: impl Fn(f64) -> bool) -> bool {
    worst.is_some_and(|(value, ..)| condition(value))
}

fn describe(worst: &Worst, format: impl Fn(f64) -> String) -> String {
    match worst {
        Some((value, seed, good)) => format!("{} ({}, seed {seed})", format(*value), good.key()),
        None => NO_DATA.into(),
    }
}

/// Полные месяцы после прогрева.
fn measured(run: &Run) -> impl Iterator<Item = &Stats> {
    run.history.iter().filter(|stats| stats.day > WARMUP_DAYS)
}

/// Показатель каждого месяца, делённый на его среднее за второй год.
fn ratios(run: &Run, value: impl Fn(&Stats) -> f64) -> impl Iterator<Item = f64> {
    let second_year = measured(run).filter(|stats| stats.day <= WARMUP_DAYS + DAYS_PER_YEAR);
    let base = mean(second_year.map(&value));
    // Если во втором году показатель был нулевым, сравнивать не с чем: считаем это провалом.
    measured(run).map(move |stats| if base > 0.0 { value(stats) / base } else { 0.0 })
}

fn hungry_share(run: &Run) -> f64 {
    mean(measured(run).map(|stats| stats.hungry_share))
}

fn mean(values: impl Iterator<Item = f64>) -> f64 {
    let (count, sum) = values.fold((0u32, 0.0), |(count, sum), value| (count + 1, sum + value));
    sum / f64::from(count.max(1))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Три ровных года, в которых все критерии выполнены.
    fn good_run() -> Run {
        let history = (0..=36).map(|month| {
            let mut stats = Stats { day: month * DAYS_PER_MONTH, hungry_share: 0.04, ..Stats::default() };
            for good in &mut stats.goods {
                (good.price, good.sales) = (100.0, 10.0);
            }
            stats
        });
        Run { seed: 7, history: history.collect(), longest_empty: [90; Good::COUNT], fingerprint: 0 }
    }

    fn verdicts(run: Run) -> Vec<bool> {
        evaluate(&[Ok(good_run()), Ok(run)], Duration::from_secs(4)).iter().map(|c| c.passed).collect()
    }

    #[test]
    fn values_on_the_threshold_pass() {
        let mut run = good_run();
        run.history[30].goods[1].sales = 2.0;
        run.history[30].goods[1].price = 20.0;
        run.history[31].goods[1].price = 500.0;
        assert_eq!(verdicts(run), [true; 6]);
    }

    #[test]
    fn each_violation_fails_its_own_criterion() {
        let failed_only = |index: usize, change: fn(&mut Run)| {
            let mut run = good_run();
            change(&mut run);
            let expected: Vec<bool> = (0..6).map(|i| i != index).collect();
            assert_eq!(verdicts(run), expected);
        };
        failed_only(1, |run| run.history[30].goods[0].sales = 1.9);
        failed_only(1, |run| run.history.iter_mut().for_each(|stats| stats.goods[2].sales = 0.0));
        failed_only(2, |run| run.history[36].goods[2].price = 19.0);
        failed_only(2, |run| run.history[25].goods[2].price = 501.0);
        failed_only(3, |run| run.longest_empty[1] = 91);
        failed_only(4, |run| run.history.iter_mut().for_each(|stats| stats.hungry_share = 0.051));
    }

    #[test]
    fn warmup_is_ignored() {
        let mut run = good_run();
        for stats in &mut run.history[..=12] {
            stats.hungry_share = 1.0;
            stats.goods = Default::default();
        }
        assert_eq!(verdicts(run), [true; 6]);
    }

    #[test]
    fn crash_and_slowness_fail() {
        let results = [Ok(good_run()), Err("seed 8, день 5: деньги не сходятся".to_string())];
        let criteria = evaluate(&results, Duration::from_secs(4));
        assert!(!criteria[0].passed);
        assert!(criteria[0].measured.contains("день 5"));
        assert!(!evaluate(&[Ok(good_run())], Duration::from_secs(5))[5].passed);
        assert!(evaluate(&[Err("сбой".into())], Duration::ZERO).iter().all(|c| !c.passed));
    }
}
