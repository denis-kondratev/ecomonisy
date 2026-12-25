//! Критерии готовности этапа 1 из `docs/plans/stage-1.md`. Пороги меняются только вместе с планом.

use std::time::Duration;

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, MIN_PRICE, Stats};

use crate::{Run, WARMUP_DAYS};

pub const PLAN_SEEDS: u32 = 20;
pub const PLAN_YEARS: u32 = 10;

const MIN_SALES_RATIO: f64 = 0.2;
const MIN_PRICE_RATIO: f64 = 1.0 / 5.0;
const MAX_PRICE_RATIO: f64 = 5.0;
const MAX_EMPTY_DAYS: u32 = 3 * DAYS_PER_MONTH;
const MAX_HUNGRY_SHARE: f64 = 0.05;
const MAX_DURATION: Duration = Duration::from_secs(5);
const MIN_DRIFT: f64 = 0.70;
const MAX_DRIFT: f64 = 1.40;

pub struct Criterion {
    name: &'static str,
    threshold: String,
    measured: String,
    pub passed: bool,
}

/// Каждый критерий должен выполняться на каждом seed, поэтому показываем худшее значение.
/// Сорванный прогон не измерен до конца, поэтому с ним не выполнен ни один критерий.
pub fn evaluate(results: &[Result<Run, String>], single_run: Duration) -> Vec<Criterion> {
    let runs: Vec<&Run> = results.iter().flatten().collect();
    let first_error = results.iter().find_map(|result| result.as_ref().err());
    let failures = results.len() - runs.len();

    let sales = worst(&runs, f64::min, |run, good| {
        ratios(run, good, |stats| stats.goods[good as usize].sales).fold(f64::INFINITY, f64::min)
    });
    let price = |stats: &Stats, good: Good| stats.goods[good as usize].price.unwrap_or(0.0);
    let low = worst(&runs, f64::min, |run, good| {
        ratios(run, good, |stats| price(stats, good)).fold(f64::INFINITY, f64::min)
    });
    let high =
        worst(&runs, f64::max, |run, good| ratios(run, good, |stats| price(stats, good)).fold(0.0, f64::max));
    let empty = worst(&runs, f64::max, |run, good| f64::from(run.longest_empty[good as usize]));
    let hungry = runs.iter().map(|run| (hungry_share(run), run.seed)).max_by(|a, b| a.0.total_cmp(&b.0));

    // Без последнего года после второго дрейфа не измерить ни на одном seed.
    let drifts_measured = runs.iter().all(|run| {
        last_day(run) >= WARMUP_DAYS + 2 * DAYS_PER_YEAR
            && existing_goods(run).all(|good| last_day(run) >= run.warmup[good as usize] + 2 * DAYS_PER_YEAR)
    });
    let drift_runs = if drifts_measured { runs.as_slice() } else { &[] };
    let falling = worst(drift_runs, f64::min, price_drift);
    let rising = worst(drift_runs, f64::max, price_drift);

    let mut criteria = vec![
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
            name: "Торговля не замирает: продажи за месяц к среднему за базовый год",
            threshold: format!("≥ {MIN_SALES_RATIO:.2}"),
            measured: describe(&sales, |value| format!("{value:.2}")),
            passed: holds(&sales, |value| value >= MIN_SALES_RATIO),
        },
        Criterion {
            name: "Цены устойчивы: цена за месяц к средней за базовый год",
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
            passed: single_run < MAX_DURATION,
        },
        Criterion {
            name: "Цены не дрейфуют: средняя за последний год к средней за базовый год",
            threshold: format!("от {MIN_DRIFT:.2} до {MAX_DRIFT:.2}"),
            measured: if drifts_measured {
                let show = |worst| describe(worst, |value| format!("{value:.2}"));
                format!("от {} до {}", show(&falling), show(&rising))
            } else {
                "не измерить, нужно хотя бы 3 года".into()
            },
            passed: holds(&falling, |value| value >= MIN_DRIFT) && holds(&rising, |value| value <= MAX_DRIFT),
        },
    ];
    if failures > 0 {
        for criterion in &mut criteria[1..] {
            criterion.passed = false;
            criterion.measured += &format!(", но прогонов сорвано: {failures}");
        }
    }
    criteria
}

/// Цена, которая упёрлась в нижнюю границу, рынком уже не управляется. Это подсказка, а не критерий.
pub fn price_floor_warnings<'a>(runs: impl Iterator<Item = &'a Run>) -> Vec<String> {
    let mut first_days: [Vec<(u32, u32)>; Good::COUNT] = Default::default();
    for run in runs {
        for good in Good::ALL {
            // Малые покупки округляются вверх, поэтому средняя цена чуть выше самой границы.
            let at_floor = |stats: &&Stats| {
                stats.goods[good as usize].price.is_some_and(|price| price < 2.0 * MIN_PRICE)
            };
            if let Some(stats) = run.history.iter().find(at_floor) {
                first_days[good as usize].push((stats.day, run.seed));
            }
        }
    }
    let found = Good::ALL.into_iter().zip(first_days);
    found
        .filter_map(|(good, days)| {
            let (day, seed) = days.iter().min()?;
            Some(format!(
                "Внимание: цена {} упала до нижней границы, таких прогонов {}, раньше всех – день {day}, seed {seed}",
                good.key(),
                days.len()
            ))
        })
        .collect()
}

pub fn print(criteria: &[Criterion]) {
    println!(
        "\nКритерии готовности этапа 1, худшее значение по всем seed.\nБазовый год – 2-й, для телефонов – 5-й: до него идёт первая волна."
    );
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
        for good in existing_goods(run) {
            let value = measure(run, good);
            if result.is_none_or(|(current, ..)| value != current && pick(current, value) == value) {
                result = Some((value, run.seed, good));
            }
        }
    }
    result
}

/// Товары, которые есть в этом мире. Выключенную новинку проверять незачем.
fn existing_goods(run: &Run) -> impl Iterator<Item = Good> {
    let last = run.history.last();
    let exists = move |good: usize| last.is_some_and(|stats| stats.goods[good].price.is_some());
    Good::ALL
        .into_iter()
        .filter(move |&good| exists(good as usize) && last_day(run) > run.warmup[good as usize])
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
fn measured(run: &Run, warmup: u32) -> impl Iterator<Item = &Stats> {
    run.history.iter().filter(move |stats| stats.day > warmup)
}

/// Показатель каждого месяца, делённый на его среднее за первый год после прогрева товара.
fn ratios(run: &Run, good: Good, value: impl Fn(&Stats) -> f64) -> impl Iterator<Item = f64> {
    let warmup = run.warmup[good as usize];
    let base_year = measured(run, warmup).filter(|stats| stats.day <= warmup + DAYS_PER_YEAR);
    let base = mean(base_year.map(&value));
    // Если в базовом году показатель был нулевым, сравнивать не с чем: считаем это провалом.
    measured(run, warmup).map(move |stats| if base > 0.0 { value(stats) / base } else { 0.0 })
}

fn last_day(run: &Run) -> u32 {
    run.history.last().map_or(0, |stats| stats.day)
}

/// Средняя цена последнего года, делённая на среднюю базового.
fn price_drift(run: &Run, good: Good) -> f64 {
    let year_ending = |end: u32| {
        let months = run.history.iter().filter(move |s| s.day > end - DAYS_PER_YEAR && s.day <= end);
        mean(months.filter_map(|stats| stats.goods[good as usize].price))
    };
    year_ending(last_day(run)) / year_ending(run.warmup[good as usize] + DAYS_PER_YEAR)
}

fn hungry_share(run: &Run) -> f64 {
    mean(measured(run, WARMUP_DAYS).map(|stats| stats.hungry_share))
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
                (good.price, good.sales) = (Some(100.0), 10.0);
            }
            stats
        });
        Run {
            seed: 7,
            history: history.collect(),
            warmup: [WARMUP_DAYS; Good::COUNT],
            longest_empty: [90; Good::COUNT],
            bot_years: Vec::new(),
            fingerprint: 0,
        }
    }

    fn verdicts(run: Run) -> Vec<bool> {
        evaluate(&[Ok(good_run()), Ok(run)], Duration::from_secs(4)).iter().map(|c| c.passed).collect()
    }

    #[test]
    fn values_on_the_threshold_pass() {
        let mut run = good_run();
        run.history[30].goods[1].sales = 2.0;
        run.history[30].goods[1].price = Some(20.0);
        run.history[31].goods[1].price = Some(500.0);
        assert_eq!(verdicts(run), [true; 7]);
    }

    #[test]
    fn each_violation_fails_its_own_criterion() {
        let failed_only = |index: usize, change: fn(&mut Run)| {
            let mut run = good_run();
            change(&mut run);
            let expected: Vec<bool> = (0..7).map(|i| i != index).collect();
            assert_eq!(verdicts(run), expected);
        };
        failed_only(1, |run| run.history[30].goods[0].sales = 1.9);
        failed_only(1, |run| run.history.iter_mut().for_each(|stats| stats.goods[2].sales = 0.0));
        failed_only(2, |run| run.history[36].goods[2].price = Some(19.0));
        failed_only(2, |run| run.history[25].goods[2].price = Some(501.0));
        failed_only(3, |run| run.longest_empty[1] = 91);
        failed_only(4, |run| run.history.iter_mut().for_each(|stats| stats.hungry_share = 0.051));
    }

    /// Критерий 3 сравнивает цену со вторым годом в пять раз грубее и такого спада не видит.
    #[test]
    fn slow_drift_fails_only_the_drift_criterion() {
        let last_year_price = |price: f64| {
            let mut run = good_run();
            run.history[25..].iter_mut().for_each(|stats| stats.goods[1].price = Some(price));
            verdicts(run)
        };
        let drifted = [true, true, true, true, true, true, false];
        assert_eq!(last_year_price(70.0), [true; 7]);
        assert_eq!(last_year_price(69.0), drifted);
        assert_eq!(last_year_price(140.0), [true; 7]);
        assert_eq!(last_year_price(141.0), drifted);
    }

    #[test]
    fn drift_needs_a_year_after_the_second() {
        let mut run = good_run();
        run.history.truncate(36);
        let criteria = evaluate(&[Ok(run)], Duration::from_secs(4));
        assert!(!criteria[6].passed);
        assert!(criteria[6].measured.contains("не измерить"));
        assert!(criteria[..6].iter().all(|criterion| criterion.passed));
    }

    #[test]
    fn price_on_the_floor_gives_a_warning() {
        let warnings = |run: Run| price_floor_warnings([good_run(), run].iter());
        assert!(warnings(good_run()).is_empty());
        let mut run = good_run();
        run.history[4].goods[2].price = Some(MIN_PRICE);
        let found = warnings(run);
        assert_eq!(found.len(), 1);
        assert!(found[0].contains("tools") && found[0].contains("день 120"), "{found:?}");
    }

    #[test]
    fn warmup_is_ignored() {
        let mut run = good_run();
        for stats in &mut run.history[..=12] {
            stats.hungry_share = 1.0;
            stats.goods = Default::default();
        }
        assert_eq!(verdicts(run), [true; 7]);
    }

    #[test]
    fn crash_and_slowness_fail() {
        let results = [Ok(good_run()), Err("seed 8, день 5: деньги не сходятся".to_string())];
        let criteria = evaluate(&results, Duration::from_secs(4));
        assert!(criteria.iter().all(|criterion| !criterion.passed), "сорванный прогон не измерен");
        assert!(criteria[0].measured.contains("день 5"));
        assert!(!evaluate(&[Ok(good_run())], Duration::from_secs(5))[5].passed);
        assert!(evaluate(&[Err("сбой".into())], Duration::ZERO).iter().all(|c| !c.passed));
    }

    /// У телефонов свой базовый год: первая волна продаж нарушением не считается.
    #[test]
    fn phones_have_their_own_base_year() {
        let phones = Good::Phones as usize;
        let mut run = good_run();
        run.warmup[phones] = 720;
        run.history[..=24].iter_mut().for_each(|stats| stats.goods[phones].price = None);
        run.history[24].goods[phones].sales = 500.0;
        assert_eq!(verdicts(run)[1..6], [true; 5]);

        let mut run = good_run();
        run.warmup[phones] = 720;
        run.history[36].goods[phones].sales = 1.0;
        assert!(!verdicts(run)[1]);
    }

    /// Выключенного товара в мире нет, требовать от него продаж незачем.
    #[test]
    fn missing_goods_are_skipped() {
        let mut run = good_run();
        for stats in &mut run.history {
            stats.goods[Good::Shows as usize] = Default::default();
        }
        assert_eq!(verdicts(run), [true; 7]);
    }
}
