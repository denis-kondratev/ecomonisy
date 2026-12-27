//! Критерии готовности: 1–7 из `docs/plans/stage-1.md`, 8–10 из `docs/plans/stage-2a.md`,
//! 11–13 из `docs/plans/stage-2b.md`, 14–16 из `docs/plans/stage-2c.md`,
//! 17–18 из `docs/plans/stage-2c1.md`, 19–20 из `docs/plans/stage-2d1.md`, 21–24 и новый способ мерить 14 из
//! `docs/plans/stage-2d2.md`, 25–27 из `docs/plans/stage-2g.md`, 28–31 из
//! `docs/plans/stage-3a.md`, 32 из `docs/plans/stage-3a1.md`, 33–34 из `docs/plans/stage-3a2.md`. Пороги меняются только вместе с планом.

use std::time::Duration;

use economy_core::{COIN, DAYS_PER_MONTH, DAYS_PER_YEAR, Good, MIN_PRICE, Stats, WEALTH_GROUPS};

use crate::care::CareYear;
use crate::firms::FirmYear;
use crate::growth::{base_prices, output_value, sales_value};
use crate::hires::kept_share;
use crate::quality::QualityYear;
use crate::trade::TradeYear;
use crate::trend::{Leaders, Spread, Trend};
use crate::{Run, WARMUP_DAYS};

pub const PLAN_SEEDS: u32 = 20;
pub const PLAN_YEARS: u32 = 10;
/// Столько живут миры, в которых ищем дно у цен.
pub const LONG_YEARS: u32 = 30;

const MIN_SALES_RATIO: f64 = 0.2;
const MIN_PRICE_RATIO: f64 = 1.0 / 5.0;
const MAX_PRICE_RATIO: f64 = 5.0;
const MAX_EMPTY_DAYS: u32 = 3 * DAYS_PER_MONTH;
const MAX_HUNGRY_SHARE: f64 = 0.05;
const MAX_DURATION: Duration = Duration::from_secs(5);
const MIN_DRIFT: f64 = 0.70;
const MAX_DRIFT: f64 = 1.40;
const LARGE_HALL: f64 = 500.0;
const MIN_LARGE_HALL_WORLDS: f64 = 0.5;
const MIN_QUALITY_RATIO: f64 = 1.5;
const MIN_TURNOVER: f64 = 0.25;
/// В долях обычного дома.
const MIN_POOR_HOME: f64 = 0.5;
const MIN_LEVEL_GAP: f64 = 3.0;
const MIN_CURED_SHARE: f64 = 0.5;
const MAX_CROWDING: f64 = 0.5;
const MIN_TRADERS: f64 = 10.0;
const MIN_TRADER_INCOME: f64 = 0.5;
const MIN_TEAMS: f64 = 5.0;
const MIN_CLOSED: f64 = 3.0;
const MIN_JOBLESS: f64 = 0.01;
const MAX_JOBLESS: f64 = 0.2;
const MIN_KEPT: f64 = 0.5;
/// На столько голодных среди бедных может быть больше, чем без фирм.
const MAX_EXTRA_HUNGRY: f64 = 0.01;
/// Малые покупки округляются вверх, поэтому у самой границы средняя цена бывает чуть выше неё.
const AT_FLOOR: f64 = 2.0 * MIN_PRICE;

pub struct Criterion {
    name: &'static str,
    threshold: String,
    measured: String,
    pub passed: bool,
    /// Только показываем: на итог и код выхода не влияет.
    pub for_reference: bool,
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
            for_reference: false,
        },
        Criterion {
            name: "Торговля не замирает: продажи за месяц к среднему за базовый год",
            threshold: format!("≥ {MIN_SALES_RATIO:.2}"),
            measured: describe(&sales, |value| format!("{value:.2}")),
            passed: holds(&sales, |value| value >= MIN_SALES_RATIO),
            for_reference: false,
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
            for_reference: false,
        },
        Criterion {
            name: "Профессии не пустуют: дней подряд без работников",
            threshold: format!("≤ {MAX_EMPTY_DAYS}"),
            measured: describe(&empty, |value| format!("{value}")),
            passed: holds(&empty, |value| value <= f64::from(MAX_EMPTY_DAYS)),
            for_reference: false,
        },
        Criterion {
            name: "Голодных в среднем",
            threshold: format!("≤ {:.0}%", MAX_HUNGRY_SHARE * 100.0),
            measured: match hungry {
                Some((share, seed)) => format!("{:.2}% (seed {seed})", share * 100.0),
                None => NO_DATA.into(),
            },
            passed: hungry.is_some_and(|(share, _)| share <= MAX_HUNGRY_SHARE),
            for_reference: false,
        },
        Criterion {
            name: "Скорость одного прогона",
            threshold: format!("< {} с", MAX_DURATION.as_secs()),
            measured: format!("{:.2} с", single_run.as_secs_f64()),
            passed: single_run < MAX_DURATION,
            for_reference: false,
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
            for_reference: false,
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

/// Критерии моды. Здесь важен не худший seed, а среднее по всем: у каждого есть 95% интервал.
/// `calm` – те же миры без зависти.
pub fn evaluate_trend(results: &[Result<Run, String>], calm: &[Result<Trend, String>]) -> Vec<Criterion> {
    // Пара пропадает, если не измерена хотя бы в одном мире, и тогда критерий не выполнен.
    let leaders = |value: fn(&Leaders) -> f64| -> Option<Vec<f64>> {
        results.iter().map(|run| run.as_ref().ok()?.trend.leaders.as_ref().map(value)).collect()
    };
    let gain = |value: fn(&Spread) -> f64| -> Option<Vec<f64>> {
        let pairs = results.iter().zip(calm);
        pairs
            .map(|(run, calm)| {
                let (run, calm) = (run.as_ref().ok()?, calm.as_ref().ok()?);
                Some(value(run.trend.spread.as_ref()?) - value(calm.spread.as_ref()?))
            })
            .collect()
    };
    let (ambition, resolve) =
        (Interval::of(leaders(|first| first.ambition)), Interval::of(leaders(|first| first.resolve)));
    let owners = Interval::of(gain(|spread| spread.envious_owners));
    let near = Interval::of(gain(|spread| spread.near));
    let threshold = || "интервал выше нуля".to_string();
    vec![
        Criterion {
            name: "Начинают амбициозные и решительные: первые 10% покупателей минус все боты",
            threshold: threshold(),
            measured: format!("амбициозность {}, решимость {}", show(ambition, 3), show(resolve, 3)),
            passed: is_positive(ambition) && is_positive(resolve),
            for_reference: false,
        },
        Criterion {
            name: "Зависть работает: доля владельцев среди самых завистливых, с завистью минус без неё",
            threshold: threshold(),
            measured: show(owners, 3),
            passed: is_positive(owners),
            for_reference: false,
        },
        Criterion {
            name: "Мода идёт от знакомых: соседство покупателей, с завистью минус без неё",
            threshold: threshold(),
            measured: show(near, 3),
            passed: is_positive(near),
            for_reference: true,
        },
    ]
}

/// Критерии развития. `plain` – те же миры без опыта, машин и охвата.
pub fn evaluate_growth(results: &[Result<Run, String>], plain: &[Result<Run, String>]) -> Vec<Criterion> {
    let gaps = results.iter().map(|run| Some(run.as_ref().ok()?.skill_gap? / COIN as f64));
    let gap = Interval::of(gaps.collect());
    let extra = Interval::of(output_gains(results, plain));
    let halls: Option<Vec<f64>> = results.iter().map(|run| Some(last_hall(run.as_ref().ok()?))).collect();
    let halls = halls.filter(|halls| !halls.is_empty());
    let large = |halls: &[f64]| halls.iter().filter(|&&seats| seats >= LARGE_HALL).count();
    vec![
        Criterion {
            name: "Опыт окупается: доход опытной трети минус неопытной в одной профессии, монет в день",
            threshold: "интервал выше нуля".into(),
            measured: show(gap, 2),
            passed: is_positive(gap),
            for_reference: false,
        },
        Criterion {
            name: "Развитие повышает выпуск: в последний год в ценах базового, к миру без развития, на долю",
            threshold: "интервал выше нуля".into(),
            measured: show(extra, 3),
            passed: is_positive(extra),
            for_reference: false,
        },
        Criterion {
            name: "Большой зал возможен: миров, где в последний день есть зал от 500 мест",
            threshold: format!("≥ {:.0}%", MIN_LARGE_HALL_WORLDS * 100.0),
            measured: halls.as_ref().map_or(NO_DATA.into(), |halls| {
                let largest = halls.iter().copied().fold(0.0, f64::max);
                format!("{} из {}, самый большой {largest:.0}", large(halls), halls.len())
            }),
            passed: halls
                .is_some_and(|halls| large(&halls) as f64 >= MIN_LARGE_HALL_WORLDS * halls.len() as f64),
            for_reference: false,
        },
    ]
}

/// Критерии качества, все за последний год. `simple` – те же миры без качества.
pub fn evaluate_quality(results: &[Result<Run, String>], simple: &[Result<Run, String>]) -> Vec<Criterion> {
    let phones = |year: &QualityYear| year.of(Good::Phones).cloned();
    let gap = Interval::of(last_years(results, |year| {
        let owned = year.phones?;
        Some(owned[WEALTH_GROUPS - 1].owned_quality()? - owned[0].owned_quality()?)
    }));
    let turnover = Interval::of(turnover_gains(results, simple));
    let ratio = Interval::of(last_years(results, |year| {
        let bought = phones(year)?;
        Some(bought.fine.quality / bought.simple.quality)
    }));
    vec![
        Criterion {
            name: "У богатых и бедных разное: качество телефонов в конце последнего года, богатая пятая часть минус бедная",
            threshold: "интервал выше нуля".into(),
            measured: show(gap, 2),
            passed: is_positive(gap),
            for_reference: false,
        },
        Criterion {
            name: "Деньги снова ходят: % денег, которые тратят за день, минус то же в мире без качества",
            threshold: "интервал выше нуля".into(),
            measured: show(turnover, 3),
            passed: is_positive(turnover),
            for_reference: false,
        },
        Criterion {
            name: "Мастера расходятся: лучшая десятая часть телефонов к простейшей, по качеству",
            threshold: format!("среднее ≥ {MIN_QUALITY_RATIO}"),
            measured: show(ratio, 2),
            passed: ratio.is_some_and(|ratio| ratio.mean >= MIN_QUALITY_RATIO),
            for_reference: false,
        },
    ]
}

/// Критерии денег. `long` – те же миры за 30 лет.
pub fn evaluate_money(results: &[Result<Run, String>], long: &[Result<Run, String>]) -> Vec<Criterion> {
    let turnover = Interval::of(last_years(results, |year| Some(year.turnover * 100.0)));
    let runs: Vec<&Run> = long.iter().flatten().collect();
    let lowest = worst(&runs, f64::min, |run, good| run.lowest_price[good as usize]);
    let hungry = (!runs.is_empty()).then(|| mean(runs.iter().map(|run| last_year_hungry(run))));
    vec![
        Criterion {
            name: "Нет дна у цен: за 30 лет самая низкая цена дня, единиц; голодных в последний год",
            threshold: format!("≥ {AT_FLOOR:.0}, ≤ {:.0}%", MAX_HUNGRY_SHARE * 100.0),
            measured: format!(
                "{}; {}",
                describe(&lowest, |value| format!("{value:.0}")),
                hungry.map_or(NO_DATA.into(), |share| format!("{:.2}%", share * 100.0))
            ),
            passed: runs.len() == long.len()
                && holds(&lowest, |value| value >= AT_FLOOR)
                && hungry.is_some_and(|share| share <= MAX_HUNGRY_SHARE),
            for_reference: false,
        },
        Criterion {
            name: "Оборот вырос: в последний год тратят за день, % всех денег",
            threshold: format!("среднее ≥ {MIN_TURNOVER}"),
            measured: show(turnover, 3),
            passed: turnover.is_some_and(|turnover| turnover.mean >= MIN_TURNOVER),
            for_reference: false,
        },
    ]
}

/// Критерии дома, оба за последний год. `homeless` – те же миры без домов и мебели.
pub fn evaluate_home(results: &[Result<Run, String>], homeless: &[Result<Run, String>]) -> Vec<Criterion> {
    let home = Interval::of(last_years(results, |year| Some(year.homes?[0].size)));
    let turnover = Interval::of(turnover_gains(results, homeless));
    vec![
        Criterion {
            name: "У бедных есть крыша: средний дом бедной пятой части, в долях обычного",
            threshold: format!("среднее ≥ {MIN_POOR_HOME}"),
            measured: show(home, 2),
            passed: home.is_some_and(|home| home.mean >= MIN_POOR_HOME),
            for_reference: false,
        },
        Criterion {
            name: "Дом и мебель ускоряют деньги: % денег, которые тратят за день, минус то же без них",
            threshold: "интервал выше нуля".into(),
            measured: show(turnover, 3),
            passed: is_positive(turnover),
            for_reference: false,
        },
    ]
}

/// Критерии заботы о себе. `unschooled` – те же миры без уроков, `long` – те же миры за 30 лет.
pub fn evaluate_care(
    results: &[Result<Run, String>],
    unschooled: &[Result<Run, String>],
    long: &[Result<Run, String>],
) -> Vec<Criterion> {
    let last = |runs: &[Result<Run, String>], value: fn(&CareYear) -> Option<f64>| -> Option<Vec<f64>> {
        runs.iter().map(|run| value(run.as_ref().ok()?.care_years.last()?)).collect()
    };
    let levels = Interval::of(last(results, |year| Some(year.highest_level - year.lowest_level)));
    let cured = Interval::of(last(results, |year| year.fifths[0].cured_share()));
    let skill = |runs| last(runs, |year| Some(year.skill));
    let gains = skill(results).zip(skill(unschooled)).map(|(with, without)| {
        with.into_iter().zip(without).map(|(with, without)| with - without).collect::<Vec<_>>()
    });
    let gain = Interval::of(gains);
    let crowding: Option<Vec<_>> = long
        .iter()
        .map(|run| {
            let run = run.as_ref().ok()?;
            run.crowding.map(|(share, good, day)| (share, good, day, run.seed))
        })
        .collect();
    let crowding = crowding.and_then(|worlds| worlds.into_iter().max_by(|a, b| a.0.total_cmp(&b.0)));
    vec![
        Criterion {
            name: "Останавливаются на разных уровнях: уровень жизни верхней десятой части ботов минус нижней",
            threshold: format!("среднее ≥ {MIN_LEVEL_GAP}"),
            measured: show(levels, 2),
            passed: levels.is_some_and(|gap| gap.mean >= MIN_LEVEL_GAP),
            for_reference: false,
        },
        Criterion {
            name: "Бедных лечат: какую часть болезней бедной пятой части сняли врачи за последний год",
            threshold: format!("среднее ≥ {MIN_CURED_SHARE}"),
            measured: show(cured, 3),
            passed: cured.is_some_and(|share| share.mean >= MIN_CURED_SHARE),
            for_reference: false,
        },
        Criterion {
            name: "Уроки ускоряют опыт: средний опыт в своём деле минус то же в мире без уроков",
            threshold: "интервал выше нуля".into(),
            measured: show(gain, 3),
            passed: is_positive(gain),
            for_reference: false,
        },
        Criterion {
            name: "Полмира не делает одно и то же: за 30 лет самая большая доля в одной профессии после 5-го года",
            threshold: format!("≤ {:.0}%", MAX_CROWDING * 100.0),
            measured: crowding.map_or(NO_DATA.into(), |(share, good, day, seed)| {
                let year = (day - 1) / DAYS_PER_YEAR + 1;
                format!("{:.1}% ({}, год {year}, seed {seed})", share * 100.0, good.key())
            }),
            passed: crowding.is_some_and(|(share, ..)| share <= MAX_CROWDING),
            for_reference: false,
        },
    ]
}

/// Торговля: `idle` – те же миры без торговцев.
pub fn evaluate_trade(results: &[Result<Run, String>], idle: &[Result<Run, String>]) -> Vec<Criterion> {
    let traders = Interval::of(last_trade(results, |year| Some(year.traders)));
    let income = relative_income(results);
    let closer = Interval::of(spread_changes(results, idle));
    let sold = Interval::of(sales_gains(results, idle));
    vec![
        Criterion {
            name: "Торговцы появляются сами и живут этим: сколько их в конце и их средний доход к доходу остальных",
            threshold: format!("среднее ≥ {MIN_TRADERS} и доход ≥ {MIN_TRADER_INCOME}"),
            measured: format!(
                "{}, доход {}",
                show(traders, 1),
                income.map_or(NO_DATA.into(), |ratio| format!("{ratio:.2}"))
            ),
            passed: traders.is_some_and(|traders| traders.mean >= MIN_TRADERS)
                && income.is_some_and(|ratio| ratio >= MIN_TRADER_INCOME),
            for_reference: false,
        },
        Criterion {
            name: "Торговцы сближают цены: разброс цен между сёлами минус то же без торговцев",
            threshold: "интервал ниже нуля".into(),
            measured: show(closer, 4),
            passed: closer.is_some_and(|change| change.mean + change.half < 0.0),
            for_reference: false,
        },
        Criterion {
            name: "От торговли миру лучше: насколько больше куплено для себя, чем без торговцев",
            threshold: "интервал выше нуля".into(),
            measured: show(sold, 4),
            passed: is_positive(sold),
            for_reference: false,
        },
    ]
}

fn last_trade(runs: &[Result<Run, String>], value: impl Fn(&TradeYear) -> Option<f64>) -> Option<Vec<f64>> {
    runs.iter().map(|run| value(run.as_ref().ok()?.trade_years.last()?)).collect()
}

/// Средний доход торговца к среднему доходу остальных. Миры, где торговцев за год не было, доход не меряют.
fn relative_income(results: &[Result<Run, String>]) -> Option<f64> {
    let years =
        results.iter().map(|run| run.as_ref().ok()?.trade_years.last()).collect::<Option<Vec<_>>>()?;
    let ratios: Vec<f64> =
        years.iter().filter_map(|year| Some(year.trader_income? / year.other_income)).collect();
    (!ratios.is_empty()).then(|| mean(ratios.into_iter()))
}

fn spread_changes(results: &[Result<Run, String>], idle: &[Result<Run, String>]) -> Option<Vec<f64>> {
    let spread = |runs| last_trade(runs, |year| year.spread);
    Some(spread(results)?.into_iter().zip(spread(idle)?).map(|(with, without)| with - without).collect())
}

/// На какую долю больше куплено за последний год. Цены у обоих миров одни.
fn sales_gains(results: &[Result<Run, String>], idle: &[Result<Run, String>]) -> Option<Vec<f64>> {
    let pairs = results.iter().zip(idle);
    pairs
        .map(|(run, idle)| {
            let (run, idle) = (run.as_ref().ok()?, idle.as_ref().ok()?);
            let prices = base_prices(&idle.history, &idle.warmup);
            let usual = sales_value(&idle.history, &prices);
            (usual > 0.0).then(|| sales_value(&run.history, &prices) / usual - 1.0)
        })
        .collect()
}

/// Фирмы: `solo` – те же миры, где никто не нанимает.
pub fn evaluate_firms(results: &[Result<Run, String>], solo: &[Result<Run, String>]) -> Vec<Criterion> {
    let teams = Interval::of(last_firms(results, |year| Some(year.teams)));
    let closed = Interval::of(last_firms(results, |year| Some(year.closed)));
    let jobless = Interval::of(last_firms(results, |year| Some(year.jobless)));
    let sold = Interval::of(sales_gains(results, solo));
    let ambition = ambition_gap(results);
    let kept = kept_hires(results);
    vec![
        Criterion {
            name: "Фирмы появляются и закрываются сами: сколько в конце фирм хотя бы с двумя работниками и сколько закрылось",
            threshold: format!("в среднем ≥ {MIN_TEAMS} и ≥ {MIN_CLOSED}"),
            measured: format!("{}, закрылось {}", show(teams, 1), show(closed, 1)),
            passed: teams.is_some_and(|teams| teams.mean >= MIN_TEAMS)
                && closed.is_some_and(|closed| closed.mean >= MIN_CLOSED),
            for_reference: false,
        },
        Criterion {
            name: "Безработица есть, но не катастрофа: доля ботов в среднем за последний год",
            threshold: format!("от {MIN_JOBLESS:.2} до {MAX_JOBLESS:.2}"),
            measured: show(jobless, 4),
            passed: jobless.is_some_and(|jobless| (MIN_JOBLESS..=MAX_JOBLESS).contains(&jobless.mean)),
            for_reference: false,
        },
        Criterion {
            name: "С фирмами мир производит больше: насколько больше куплено для себя, чем без фирм",
            threshold: "интервал выше нуля".into(),
            measured: show(sold, 4),
            passed: is_positive(sold),
            for_reference: false,
        },
        Criterion {
            name: "Нанимают амбициозные: амбициозность владельцев минус работников",
            threshold: "интервал выше нуля".into(),
            measured: show(ambition, 3),
            passed: is_positive(ambition),
            for_reference: false,
        },
        Criterion {
            name: "Нанимают надолго: доля нанятых за годы 2–9, кто через полгода в той же фирме",
            threshold: format!("в среднем ≥ {MIN_KEPT}"),
            measured: show(kept, 3),
            passed: kept.is_some_and(|kept| kept.mean >= MIN_KEPT),
            for_reference: false,
        },
    ]
}

/// Разделение труда. `solo` – те же миры, где никто не нанимает, `long` и `long_solo` – оба за 30 лет.
pub fn evaluate_division(
    results: &[Result<Run, String>],
    solo: &[Result<Run, String>],
    long: &[Result<Run, String>],
    long_solo: &[Result<Run, String>],
) -> Vec<Criterion> {
    let gap = |with: &[Result<Run, String>], without: &[Result<Run, String>], name: &str| {
        let last = |runs| last_firms(runs, |year| year.value(name));
        let pairs = last(with).zip(last(without));
        Interval::of(pairs.map(|(with, without)| with.iter().zip(without).map(|(a, b)| a - b).collect()))
    };
    let clothes = gap(results, solo, "top10_sellers_clothes");
    let tools = gap(results, solo, "top10_sellers_tools");
    let hungry = gap(long, long_solo, "hungry_fifth1");
    vec![
        Criterion {
            name: "Производство сходится к немногим: доля 10 крупнейших продавцов минус то же без фирм",
            threshold: "оба интервала выше нуля".into(),
            measured: format!("одежда {}, инструменты {}", show(clothes, 3), show(tools, 3)),
            passed: is_positive(clothes) && is_positive(tools),
            for_reference: false,
        },
        Criterion {
            name: "Бедным не хуже: доля голодных в беднейшей пятой части в 30-м году минус то же без фирм",
            threshold: format!("верхний край ниже {MAX_EXTRA_HUNGRY}"),
            measured: show(hungry, 4),
            passed: hungry.is_some_and(|gap| gap.mean + gap.half < MAX_EXTRA_HUNGRY),
            for_reference: false,
        },
    ]
}

fn last_firms(runs: &[Result<Run, String>], value: impl Fn(&FirmYear) -> Option<f64>) -> Option<Vec<f64>> {
    runs.iter().map(|run| value(run.as_ref().ok()?.firm_years.last()?)).collect()
}

/// Мир, где в последний день некого сравнивать, разницу не меряет. Сорванный прогон – не измерено.
fn ambition_gap(results: &[Result<Run, String>]) -> Option<Interval> {
    let years = results.iter().map(|run| run.as_ref().ok()?.firm_years.last()).collect::<Option<Vec<_>>>()?;
    Interval::of(Some(years.iter().filter_map(|year| year.ambition_gap).collect()))
}

/// Мир, где никого не нанимали, эту долю не меряет. Сорванный прогон – не измерено.
fn kept_hires(results: &[Result<Run, String>]) -> Option<Interval> {
    let runs = results.iter().map(|run| run.as_ref().ok()).collect::<Option<Vec<_>>>()?;
    Interval::of(Some(runs.iter().filter_map(|run| kept_share(&run.hires, last_day(run))).collect()))
}

/// Что стоит за критериями 28–33.
pub fn firm_details(results: &[Result<Run, String>]) -> Vec<String> {
    let named =
        |name: &str, digits: usize| show(Interval::of(last_firms(results, |year| year.value(name))), digits);
    vec![
        format!("фирм с работниками: {}, работников: {}", named("firms", 1), named("hired", 1)),
        format!("в самой большой фирме работников: {}", named("largest", 1)),
        format!("доля одежды, проданной фирмами: {}", named("sold_by_firms_clothes", 3)),
        format!("во сколько раз больше успевает каждый в фирме: {}", named("speedup", 3)),
    ]
}

/// Что стоит за критериями 25–27.
pub fn trade_details(results: &[Result<Run, String>], idle: &[Result<Run, String>]) -> Vec<String> {
    let spread = |runs| show(Interval::of(last_trade(runs, |year| year.spread)), 3);
    let named = |name: &str, digits: usize| {
        let value = |year: &TradeYear| Some(year.named().into_iter().find(|(key, _)| key == name)?.1);
        show(Interval::of(last_trade(results, value)), digits)
    };
    vec![
        format!("разброс цен между сёлами: {}, без торговцев: {}", spread(results), spread(idle)),
        format!("доля перепродажи в покупках: {}", named("resold", 4)),
        format!("рейсов за год: {}, из них убыточных: {}", named("trips", 0), named("lost_trips", 2)),
    ]
}

/// Что стоит за критериями 21–24.
pub fn care_details(results: &[Result<Run, String>], long: &[Result<Run, String>]) -> Vec<String> {
    let last = |value: fn(&CareYear) -> Option<f64>, digits: usize| {
        let values = results.iter().map(|run| value(run.as_ref().ok()?.care_years.last()?));
        show(Interval::of(values.collect()), digits)
    };
    let crowded = long.iter().flatten().filter_map(|run| run.crowding);
    let crowded = crowded.filter(|&(share, ..)| share > MAX_CROWDING).count();
    vec![
        format!("средний уровень жизни в конце последнего года: {}", last(|year| Some(year.level), 2)),
        format!("доля ботов, у которых есть всё, чего они хотят: {}", last(|year| Some(year.content), 3)),
        format!(
            "какую часть болезней богатой пятой части сняли врачи: {}",
            last(|year| year.fifths[WEALTH_GROUPS - 1].cured_share(), 3)
        ),
        format!("миров, где за 30 лет больше половины ботов оказались в одной профессии: {crowded}"),
    ]
}

fn last_year_hungry(run: &Run) -> f64 {
    let months = (DAYS_PER_YEAR / DAYS_PER_MONTH) as usize;
    mean(run.history.iter().rev().take(months).map(|stats| stats.hungry_share))
}

/// Показатель последнего года в каждом мире. Не измерен хотя бы в одном – не измерен вовсе.
fn last_years(runs: &[Result<Run, String>], value: impl Fn(&QualityYear) -> Option<f64>) -> Option<Vec<f64>> {
    runs.iter().map(|run| value(run.as_ref().ok()?.quality_years.last()?)).collect()
}

/// В процентах всех денег за день.
fn turnover_gains(results: &[Result<Run, String>], simple: &[Result<Run, String>]) -> Option<Vec<f64>> {
    let turnover = |runs| last_years(runs, |year| Some(year.turnover * 100.0));
    let pairs = turnover(results)?.into_iter().zip(turnover(simple)?);
    Some(pairs.map(|(with, without)| with - without).collect())
}

/// Сколько тратят в обоих мирах и что покупают крайние пятые части.
pub fn quality_details(results: &[Result<Run, String>], simple: &[Result<Run, String>]) -> Vec<String> {
    let turnover = |runs| show(Interval::of(last_years(runs, |year| Some(year.turnover * 100.0))), 3);
    let fifth = |fifth: usize| {
        show(Interval::of(last_years(results, |year| year.of(Good::Phones)?.fifth_quality[fifth])), 2)
    };
    let worlds = results.iter().flatten();
    let without_poor = worlds.filter(|run| {
        run.quality_years.last().and_then(|year| year.of(Good::Phones)?.fifth_quality[0]).is_none()
    });
    let bought_gap = Interval::of(last_years(results, |year| {
        let bought = year.of(Good::Phones)?;
        Some(bought.fifth_quality[WEALTH_GROUPS - 1]? - bought.fifth_quality[0]?)
    }));
    // Без бедных покупателей сравнивать нечего. Здесь – только миры, где они были.
    let pairs = results.iter().flatten().filter_map(|run| {
        let bought = run.quality_years.last()?.of(Good::Phones)?;
        Some(bought.fifth_quality[WEALTH_GROUPS - 1]? - bought.fifth_quality[0]?)
    });
    vec![
        format!(
            "прежний способ для 14, качество купленных за год телефонов, богатая пятая часть минус бедная: {}",
            show(bought_gap, 2)
        ),
        format!("то же, только миры, где покупали обе: {}", show(Interval::of(Some(pairs.collect())), 2)),
        format!("тратят за день, % всех денег: {}, без качества: {}", turnover(results), turnover(simple)),
        format!(
            "качество телефонов у бедной пятой части: {}, у богатой: {}",
            fifth(0),
            fifth(WEALTH_GROUPS - 1)
        ),
        format!(
            "миров, где бедная пятая часть за последний год не купила ни одного телефона: {}",
            without_poor.count()
        ),
    ]
}

/// На какую долю больше сделано за последний год, чем в том же мире без развития. Цены у обоих миров одни.
fn output_gains(results: &[Result<Run, String>], plain: &[Result<Run, String>]) -> Option<Vec<f64>> {
    let pairs = results.iter().zip(plain);
    pairs
        .map(|(run, plain)| {
            let (run, plain) = (run.as_ref().ok()?, plain.as_ref().ok()?);
            let prices = base_prices(&plain.history, &plain.warmup);
            let usual = output_value(&plain.history, &prices);
            (usual > 0.0).then(|| output_value(&run.history, &prices) / usual - 1.0)
        })
        .collect()
}

fn last_hall(run: &Run) -> f64 {
    run.history.last().map_or(0.0, |stats| stats.largest_hall)
}

/// Зал – это места, а не зрители: рядом показываем, сколько людей приходит на самом деле.
pub fn growth_details(results: &[Result<Run, String>], plain: &[Result<Run, String>]) -> Vec<String> {
    let last = |runs: &[Result<Run, String>], value: fn(&Stats) -> f64| {
        let values = runs.iter().map(|run| Some(value(run.as_ref().ok()?.history.last()?)));
        show(Interval::of(values.collect()), 0)
    };
    vec![
        format!("мест в самом большом зале в последний день: {}", last(results, |stats| stats.largest_hall)),
        format!("то же без развития: {}", last(plain, |stats| stats.largest_hall)),
        format!(
            "зрителей в день у самого популярного артиста: {}",
            last(results, |stats| stats.largest_audience)
        ),
    ]
}

/// Меры, по которым мир не судят: они помогают понять критерий о знакомых.
pub fn trend_details(results: &[Result<Run, String>], calm: &[Result<Trend, String>]) -> Vec<String> {
    let circle = |i: usize| {
        let ratios = results.iter().map(|run| Some(run.as_ref().ok()?.trend.circles[i]? - 1.0));
        show(Interval::of(ratios.collect()), 3)
    };
    let long: Option<Vec<f64>> = results
        .iter()
        .zip(calm)
        .map(|(run, calm)| {
            let (run, calm) = (run.as_ref().ok()?, calm.as_ref().ok()?);
            Some(run.trend.spread.as_ref()?.near_long - calm.spread.as_ref()?.near_long)
        })
        .collect();
    vec![
        format!(
            "соседство покупателей с окном 180 дней, с завистью минус без неё: {}",
            show(Interval::of(long), 3)
        ),
        format!("знакомые владельцев владеют чаще остальных через 6 месяцев волны, на долю: {}", circle(0)),
        format!("то же через 12 месяцев: {}", circle(1)),
    ]
}

/// Среднее по seed и 95% интервал Стьюдента.
#[derive(Clone, Copy, Debug)]
struct Interval {
    mean: f64,
    half: f64,
    /// Обычное отклонение одного мира от среднего.
    deviation: f64,
}

impl Interval {
    /// По одному миру разброс не оценить.
    fn of(values: Option<Vec<f64>>) -> Option<Self> {
        let values = values.filter(|values| values.len() > 1)?;
        let mean = mean(values.iter().copied());
        let freedom = values.len() - 1;
        let squares: f64 = values.iter().map(|value| (value - mean).powi(2)).sum();
        let deviation = (squares / freedom as f64).sqrt();
        Some(Self { mean, half: t95(freedom) * deviation / (values.len() as f64).sqrt(), deviation })
    }
}

fn is_positive(interval: Option<Interval>) -> bool {
    interval.is_some_and(|interval| interval.mean - interval.half > 0.0)
}

fn show(interval: Option<Interval>, digits: usize) -> String {
    interval.map_or(NO_DATA.into(), |Interval { mean, half, deviation }| {
        let (low, high) = (mean - half, mean + half);
        format!(
            "{mean:+.digits$} (от {low:+.digits$} до {high:+.digits$}, разброс миров {deviation:.digits$})"
        )
    })
}

/// Квантиль Стьюдента 0,975. Между строками таблицы берём меньшее число степеней свободы: интервал чуть шире.
fn t95(freedom: usize) -> f64 {
    const TABLE: [(usize, f64); 19] = [
        (1, 12.706),
        (2, 4.303),
        (3, 3.182),
        (4, 2.776),
        (5, 2.571),
        (6, 2.447),
        (7, 2.365),
        (8, 2.306),
        (9, 2.262),
        (10, 2.228),
        (12, 2.179),
        (14, 2.145),
        (16, 2.120),
        (19, 2.093),
        (24, 2.064),
        (29, 2.045),
        (39, 2.023),
        (59, 2.001),
        (99, 1.984),
    ];
    TABLE.iter().rev().find(|&&(row, _)| row <= freedom).map_or(f64::INFINITY, |&(_, t)| t)
}

/// Цена, которая упёрлась в нижнюю границу, рынком уже не управляется. Это подсказка, а не критерий.
pub fn price_floor_warnings<'a>(runs: impl Iterator<Item = &'a Run>) -> Vec<String> {
    let mut first_days: [Vec<(u32, u32)>; Good::COUNT] = Default::default();
    for run in runs {
        for good in Good::ALL {
            let at_floor =
                |stats: &&Stats| stats.goods[good as usize].price.is_some_and(|price| price < AT_FLOOR);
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
        "\nКритерии готовности этапа 3а.2. 1–7, 17 и 24 – худшее значение по всем seed, 8–16, 18–23 и 25–34 – среднее и 95% интервал, 10 – для справки.\nБазовый год – 2-й, для телефонов – 5-й: до него идёт первая волна."
    );
    for (number, criterion) in (1..).zip(criteria) {
        println!(
            "{}  {number}. {}: {} (порог {})",
            match (criterion.passed, criterion.for_reference) {
                (true, _) => "да ",
                (false, false) => "НЕТ",
                (false, true) => "нет",
            },
            criterion.name,
            criterion.measured,
            criterion.threshold
        );
    }
    let judged: Vec<&Criterion> = criteria.iter().filter(|criterion| !criterion.for_reference).collect();
    let passed = judged.iter().filter(|criterion| criterion.passed).count();
    println!("Выполнено {passed} из {} (без справочных)", judged.len());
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
    use crate::care::CareGroup;
    use crate::hires::HireRecord;
    use crate::quality::{Home, PhoneGroup};
    use economy_core::DepartureReason;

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
            trend: Trend::default(),
            skill_gap: Some(500.0),
            quality_years: Vec::new(),
            lowest_price: [50.0; Good::COUNT],
            care_years: Vec::new(),
            crowding: None,
            idle_years: Vec::new(),
            trade_years: Vec::new(),
            firm_years: Vec::new(),
            hires: Vec::new(),
            wealth_years: Vec::new(),
            rich_sellers: Vec::new(),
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

    fn trend(ambition: f64, envious_owners: f64, near: f64) -> Trend {
        Trend {
            buyers: 100,
            leaders: Some(Leaders { ambition, resolve: 0.1, envy: 0.0 }),
            spread: Some(Spread {
                owners: 0.5,
                envious_owners,
                calm_owners: 0.5,
                near,
                far: 1.0,
                near_long: near,
            }),
            circles: [Some(1.5), Some(1.2)],
        }
    }

    /// Миры сильно отличаются друг от друга, но внутри каждого seed зависть добавляет почти одно и то же.
    #[test]
    fn trend_criteria_compare_worlds_in_pairs() {
        let verdicts = |ambition: f64, owners: f64, near: f64| {
            let worlds: Vec<Result<Run, String>> = (0..5)
                .map(|i| {
                    let shift = f64::from(i) * 0.1;
                    let small = f64::from(i % 2) * 0.01;
                    let trend =
                        trend(ambition + small, 0.3 + shift + owners + small, 1.0 + shift + near + small);
                    Ok(Run { trend, ..good_run() })
                })
                .collect();
            let calm: Vec<Result<Trend, String>> =
                (0..5).map(|i| Ok(trend(0.0, 0.3 + f64::from(i) * 0.1, 1.0 + f64::from(i) * 0.1))).collect();
            evaluate_trend(&worlds, &calm).iter().map(|criterion| criterion.passed).collect::<Vec<_>>()
        };
        assert_eq!(verdicts(0.05, 0.05, 0.05), [true; 3]);
        assert_eq!(verdicts(-0.05, 0.05, 0.05), [false, true, true]);
        assert_eq!(verdicts(0.05, 0.0, 0.05), [true, false, true]);
        assert_eq!(verdicts(0.05, 0.05, -0.05), [true, true, false]);
    }

    /// Мир, где в последний год сделано `output` каждого товара за месяц, а в зале `hall` мест.
    fn grown(output: f64, hall: f64, skill_gap: Option<f64>) -> Result<Run, String> {
        let mut run = Run { skill_gap, ..good_run() };
        for stats in &mut run.history {
            stats.goods.iter_mut().for_each(|good| good.output = output);
            stats.largest_hall = hall;
        }
        Ok(run)
    }

    #[test]
    fn growth_criteria_judge_each_measure_alone() {
        let verdicts = |output: f64, halls: [f64; 4], gap: f64| {
            let worlds: Vec<_> = halls
                .into_iter()
                .enumerate()
                .map(|(i, hall)| grown(output + i as f64, hall, Some(gap + i as f64)))
                .collect();
            let plain: Vec<_> = (0..4).map(|i| grown(100.0 + f64::from(i), 20.0, None)).collect();
            evaluate_growth(&worlds, &plain).iter().map(|criterion| criterion.passed).collect::<Vec<_>>()
        };
        assert_eq!(verdicts(150.0, [500.0, 900.0, 20.0, 20.0], 50.0), [true; 3]);
        assert_eq!(verdicts(150.0, [500.0, 900.0, 20.0, 20.0], -1.5), [false, true, true]);
        assert_eq!(verdicts(90.0, [500.0, 900.0, 20.0, 20.0], 50.0), [true, false, true]);
        assert_eq!(verdicts(150.0, [499.0, 900.0, 20.0, 20.0], 50.0), [true, true, false]);

        // Сорванный прогон или мир без опыта не измерен.
        let broken = [grown(150.0, 900.0, None), Err("сбой".into())];
        let plain = [grown(100.0, 20.0, None), grown(100.0, 20.0, None)];
        assert!(evaluate_growth(&broken, &plain).iter().all(|criterion| !criterion.passed));
    }

    /// Мир, где в последний год у бедных телефоны качества `poor`, у богатых – `rich`, а крайние десятые
    /// части отличаются в `ratio` раз.
    fn market(poor: Option<f64>, rich: f64, ratio: f64, turnover: f64) -> Result<Run, String> {
        let mut year = QualityYear { turnover, ..QualityYear::default() };
        let phones = year.goods.entry("phones").or_default();
        (phones.simple.quality, phones.fine.quality) = (1.0, ratio);
        let mut owned = [PhoneGroup::default(); WEALTH_GROUPS];
        (owned[0], owned[WEALTH_GROUPS - 1]) = (PhoneGroup::owning(poor), PhoneGroup::owning(Some(rich)));
        year.phones = Some(owned);
        Ok(Run { quality_years: vec![year], ..good_run() })
    }

    #[test]
    fn quality_criteria_judge_each_measure_alone() {
        let verdicts = |poor: Option<f64>, rich: f64, ratio: f64, turnover: f64| {
            let small = |i: u32| f64::from(i) * 0.001;
            let worlds: Vec<_> = (0..5)
                .map(|i| market(poor, rich + small(i), ratio + small(i), turnover + small(i)))
                .collect();
            let simple: Vec<_> = (0..5).map(|_| market(None, 1.0, 1.0, 0.02)).collect();
            evaluate_quality(&worlds, &simple).iter().map(|criterion| criterion.passed).collect::<Vec<_>>()
        };
        assert_eq!(verdicts(Some(1.0), 3.0, 1.5, 0.03), [true; 3]);
        assert_eq!(verdicts(Some(3.0), 1.0, 1.5, 0.03), [false, true, true]);
        assert_eq!(verdicts(Some(1.0), 3.0, 1.5, 0.01), [true, false, true]);
        assert_eq!(verdicts(Some(1.0), 3.0, 1.4, 0.03), [true, true, false]);
        assert_eq!(
            verdicts(None, 3.0, 1.5, 0.03),
            [false, true, true],
            "у бедных телефонов нет – не измерить"
        );
    }

    #[test]
    fn only_the_tenth_criterion_is_for_reference() {
        let worlds = [Ok(good_run()), Ok(good_run())];
        let calm = [Ok(Trend::default()), Ok(Trend::default())];
        let mut criteria = evaluate(&worlds, Duration::from_secs(4));
        criteria.extend(evaluate_trend(&worlds, &calm));
        criteria.extend(evaluate_growth(&worlds, &worlds));
        criteria.extend(evaluate_quality(&worlds, &worlds));
        criteria.extend(evaluate_money(&worlds, &worlds));
        criteria.extend(evaluate_home(&worlds, &worlds));
        criteria.extend(evaluate_care(&worlds, &worlds, &worlds));
        criteria.extend(evaluate_trade(&worlds, &worlds));
        criteria.extend(evaluate_firms(&worlds, &worlds));
        criteria.extend(evaluate_division(&worlds, &worlds, &worlds, &worlds));
        let marks: Vec<bool> = criteria.iter().map(|criterion| criterion.for_reference).collect();
        assert_eq!(marks, (1..=34).map(|number| number == 10).collect::<Vec<_>>());
    }

    /// Дно ищем по всем мирам, голод – в среднем, а сорванный прогон или год без замера – не успех.
    #[test]
    fn money_criteria_need_every_price_above_the_floor() {
        let year = |turnover: f64| {
            let years = vec![QualityYear { turnover, ..QualityYear::default() }];
            Ok(Run { quality_years: years, ..good_run() })
        };
        let passed = |long: Vec<Result<Run, String>>, turnover: f64| {
            let criteria = evaluate_money(&[year(turnover), year(turnover + 0.0002)], &long);
            [criteria[0].passed, criteria[1].passed]
        };
        let at_floor = || {
            let mut run = good_run();
            run.lowest_price[Good::Shows as usize] = 1.5;
            Ok(run)
        };
        assert_eq!(passed(vec![Ok(good_run()), Ok(good_run())], 0.0025), [true, true]);
        assert_eq!(passed(vec![Ok(good_run()), at_floor()], 0.0023), [false, false]);
        assert_eq!(passed(vec![Ok(good_run()), Err("сбой".into())], 0.0025), [false, true]);
        assert_eq!(passed(Vec::new(), 0.0025), [false, true]);
    }

    /// Миры с домами сравниваются попарно с теми же мирами без них, а мир без домов крыши не меряет.
    #[test]
    fn home_criteria_judge_each_measure_alone() {
        let year = |home: Option<f64>, turnover: f64| {
            let homes = home.map(|size| [Home { size, ..Home::default() }; WEALTH_GROUPS]);
            let years = vec![QualityYear { homes, turnover, ..QualityYear::default() }];
            Ok(Run { quality_years: years, ..good_run() })
        };
        let passed = |home: Option<f64>, gain: f64| {
            let base = |i: u32| 0.002 + f64::from(i) * 0.001;
            let small = |i: u32| f64::from(i) * 0.00001;
            let worlds: Vec<_> = (0..5).map(|i| year(home, base(i) + gain + small(i))).collect();
            let homeless: Vec<_> = (0..5).map(|i| year(None, base(i))).collect();
            let criteria = evaluate_home(&worlds, &homeless);
            [criteria[0].passed, criteria[1].passed]
        };
        assert_eq!(passed(Some(0.5), 0.0002), [true, true]);
        assert_eq!(passed(Some(0.49), 0.0002), [false, true]);
        assert_eq!(passed(Some(0.5), -0.0002), [true, false]);
        assert_eq!(passed(None, 0.0002), [false, true]);
    }

    #[test]
    fn care_criteria_judge_each_measure_alone() {
        let world = |gap: f64, cured: f64, skill: f64, crowding: f64| {
            let poor = CareGroup { cured, rested: 1.0 - cured, ..CareGroup::default() };
            let mut year = CareYear { highest_level: 5.0 + gap, lowest_level: 5.0, ..CareYear::default() };
            (year.fifths[0], year.skill) = (poor, skill);
            Ok(Run { care_years: vec![year], crowding: Some((crowding, Good::Tools, 2000)), ..good_run() })
        };
        let passed = |gap: f64, cured: f64, gain: f64, crowding: f64| {
            let small = |i: u32| f64::from(i) * 0.001;
            let base = |i: u32| 0.3 + f64::from(i) * 0.1;
            let worlds: Vec<_> =
                (0..5).map(|i| world(gap, cured, base(i) + gain + small(i), crowding)).collect();
            let unschooled: Vec<_> = (0..5).map(|i| world(gap, cured, base(i), 0.0)).collect();
            evaluate_care(&worlds, &unschooled, &worlds).iter().map(|c| c.passed).collect::<Vec<_>>()
        };
        assert_eq!(passed(3.0, 0.5, 0.05, 0.5), [true; 4]);
        assert_eq!(passed(2.9, 0.5, 0.05, 0.5), [false, true, true, true]);
        assert_eq!(passed(3.0, 0.49, 0.05, 0.5), [true, false, true, true]);
        assert_eq!(passed(3.0, 0.5, -0.05, 0.5), [true, true, false, true]);
        assert_eq!(passed(3.0, 0.5, 0.05, 0.501), [true, true, true, false]);
        // Прогон короче пяти лет или сорванный критерий 24 не меряет.
        let short = [Ok(good_run()), Err("сбой".to_string())];
        assert!(evaluate_care(&short, &short, &short).iter().all(|criterion| !criterion.passed));
    }

    #[test]
    fn trade_criteria_judge_each_measure_alone() {
        let world = |traders: f64, income: f64, spread: f64, sales: f64| {
            let year = TradeYear {
                traders,
                trader_income: Some(income),
                other_income: 100.0,
                spread: Some(spread),
                ..TradeYear::default()
            };
            let mut run = good_run();
            run.history.iter_mut().skip(25).for_each(|stats| stats.goods[0].sales = sales);
            Ok(Run { trade_years: vec![year], ..run })
        };
        let passed = |traders: f64, income: f64, spread: f64, sales: f64| {
            let small = |i: u32| f64::from(i) * 0.001;
            let worlds: Vec<_> = (0..5)
                .map(|i| world(traders, income, 0.2 + spread + small(i), 10.0 + sales + small(i)))
                .collect();
            let idle: Vec<_> = (0..5).map(|_| world(0.0, 0.0, 0.2, 10.0)).collect();
            evaluate_trade(&worlds, &idle).iter().map(|c| c.passed).collect::<Vec<_>>()
        };
        assert_eq!(passed(10.0, 50.0, -0.05, 1.0), [true; 3]);
        assert_eq!(passed(9.9, 50.0, -0.05, 1.0), [false, true, true]);
        assert_eq!(passed(10.0, 49.0, -0.05, 1.0), [false, true, true]);
        assert_eq!(passed(10.0, 50.0, 0.0, 1.0), [true, false, true]);
        assert_eq!(passed(10.0, 50.0, -0.05, -1.0), [true, true, false]);
        let failed = [Ok(good_run()), Err("сбой".to_string())];
        assert!(evaluate_trade(&failed, &failed).iter().all(|criterion| !criterion.passed));
    }

    #[test]
    fn firm_criteria_judge_each_measure_alone() {
        let world = |teams: f64, closed: f64, jobless: f64, gap: Option<f64>, sales: f64| {
            let year = FirmYear { teams, closed, jobless, ambition_gap: gap, ..FirmYear::default() };
            let mut run = good_run();
            run.history.iter_mut().skip(25).for_each(|stats| stats.goods[0].sales = sales);
            Ok(Run { firm_years: vec![year], ..run })
        };
        // Из десяти нанятых во 2-м году через полгода остались `kept`.
        let hired = |run: Result<Run, String>, kept: u32| {
            let left = |i: u32| (i >= kept).then_some((30, DepartureReason::Stale));
            let hire = |i| HireRecord { day: 400, owner: 0, good: Good::Food, left: left(i), business: None };
            run.map(|run| Run { hires: (0..10).map(hire).collect(), ..run })
        };
        let passed = |teams: f64, closed: f64, jobless: f64, gap: f64, sales: f64, kept: u32| {
            let small = |i: u32| f64::from(i) * 0.001;
            let mut worlds: Vec<_> = (0..5)
                .map(|i| world(teams, closed, jobless, Some(gap + small(i)), 10.0 + sales + small(i)))
                .map(|run| hired(run, kept))
                .collect();
            // Мир без фирм в последний день разницу характеров не меряет, но остальное – да.
            worlds.push(world(teams, closed, jobless, None, 10.0 + sales));
            let solo: Vec<_> = (0..6).map(|_| world(0.0, 0.0, 0.0, None, 10.0)).collect();
            evaluate_firms(&worlds, &solo).iter().map(|c| c.passed).collect::<Vec<_>>()
        };
        assert_eq!(passed(5.0, 3.0, 0.01, 0.1, 1.0, 5), [true; 5]);
        assert_eq!(passed(4.9, 3.0, 0.2, 0.1, 1.0, 5), [false, true, true, true, true]);
        assert_eq!(passed(5.0, 2.9, 0.1, 0.1, 1.0, 5), [false, true, true, true, true]);
        assert_eq!(passed(5.0, 3.0, 0.009, 0.1, 1.0, 5), [true, false, true, true, true]);
        assert_eq!(passed(5.0, 3.0, 0.201, 0.1, 1.0, 5), [true, false, true, true, true]);
        assert_eq!(passed(5.0, 3.0, 0.1, 0.1, -1.0, 5), [true, true, false, true, true]);
        assert_eq!(passed(5.0, 3.0, 0.1, -0.1, 1.0, 5), [true, true, true, false, true]);
        assert_eq!(passed(5.0, 3.0, 0.1, 0.1, 1.0, 4), [true, true, true, true, false]);
        let failed = [Ok(good_run()), Err("сбой".to_string())];
        assert!(evaluate_firms(&failed, &failed).iter().all(|criterion| !criterion.passed));
    }

    #[test]
    fn division_criteria_judge_each_measure_alone() {
        let worlds = |clothes: f64, tools: f64, hungry: f64| -> Vec<Result<Run, String>> {
            let world = |i: u32| {
                let small = f64::from(i) * 0.0001;
                let rows = [
                    ("top10_sellers_clothes", clothes + small),
                    ("top10_sellers_tools", tools + small),
                    ("hungry_fifth1", hungry + small),
                ];
                let rows = rows.map(|(name, value)| (name.to_string(), value)).to_vec();
                Ok(Run { firm_years: vec![FirmYear { rows, ..FirmYear::default() }], ..good_run() })
            };
            (0..5).map(world).collect()
        };
        // Разницы у всех миров почти одинаковы: интервал узкий, но не нулевой.
        let solo: Vec<_> = (0..5).map(|_| worlds(0.2, 0.2, 0.05).swap_remove(0)).collect();
        let passed = |clothes: f64, tools: f64, hungry: f64| {
            let runs = worlds(clothes, tools, hungry);
            evaluate_division(&runs, &solo, &runs, &solo).iter().map(|c| c.passed).collect::<Vec<_>>()
        };
        assert_eq!(passed(0.25, 0.25, 0.059), [true, true]);
        assert_eq!(passed(0.25, 0.199, 0.04), [false, true]);
        assert_eq!(passed(0.199, 0.25, 0.04), [false, true]);
        assert_eq!(passed(0.25, 0.25, 0.0599), [true, false]);
        assert!(evaluate_division(&solo, &solo, &[], &[]).iter().all(|criterion| !criterion.passed));
    }

    #[test]
    fn trend_without_phones_or_with_one_seed_is_not_measured() {
        let phoneless =
            evaluate_trend(&[Ok(good_run()), Ok(good_run())], &[Ok(Trend::default()), Ok(Trend::default())]);
        assert!(phoneless.iter().all(|criterion| !criterion.passed && criterion.measured.contains(NO_DATA)));
        let single = evaluate_trend(
            &[Ok(Run { trend: trend(0.5, 0.9, 2.0), ..good_run() })],
            &[Ok(trend(0.0, 0.1, 1.0))],
        );
        assert!(single.iter().all(|criterion| !criterion.passed));
    }

    #[test]
    fn interval_of_known_numbers() {
        let interval = Interval::of(Some(vec![1.0, 2.0, 3.0, 4.0, 5.0])).unwrap();
        assert!((interval.mean - 3.0).abs() < 1e-12 && (interval.half - 1.963).abs() < 1e-3, "{interval:?}");
        assert_eq!((t95(19), t95(20), t95(1000)), (2.093, 2.093, 1.984));
    }
}
