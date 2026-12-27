//! Сёла и торговцы по годам: на них смотрят критерии 25–27.

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Purchase, World};

const CARRIED: [Good; 5] = [Good::Food, Good::Clothes, Good::Tools, Good::Phones, Good::Furniture];

/// Меньше сёл с продажами – и разброс цен не измерить.
const MIN_VILLAGES: usize = 3;

#[derive(Default)]
pub struct TradeDiary {
    year: TradeYear,
    years: Vec<TradeYear>,
    /// Продажи за месяц: `[село][товар]` – выручка и единицы, пересчитанные на качество 1.
    sold: Vec<[(f64, f64); Good::COUNT]>,
    /// Выпуск, купленное жителями и своё, взятое себе, за год: `[село][товар]`.
    villages: Vec<[VillageGood; Good::COUNT]>,
    totals: Totals,
}

#[derive(Clone, Copy, Default)]
struct VillageGood {
    made: f64,
    used: f64,
    /// Из `used` – привезли торговцы и сами покупатели.
    carried: f64,
    fetched: f64,
}

/// Суммы за год, из которых получаются доли.
#[derive(Clone, Copy, Default)]
struct Totals {
    trader_days: f64,
    trader_income: f64,
    other_days: f64,
    other_income: f64,
    idle_days: f64,
    /// Голодные дни торговцев и всех ботов.
    hungry_trader_days: f64,
    hungry_days: f64,
    spent: f64,
    resold: f64,
    lost_days: f64,
    trips: f64,
    lost_trips: f64,
    abandoned: f64,
    paid: f64,
    revenue: f64,
    trip_days: f64,
    trip_distance: f64,
    /// Рейсы по товарам, по порядку `CARRIED`.
    trips_with: [f64; CARRIED.len()],
    resold_goods: [f64; CARRIED.len()],
    /// Разброс цен по товарам: сумма и число месяцев, в которых его удалось измерить.
    spread: [(f64, f64); CARRIED.len()],
    priced_villages: [f64; CARRIED.len()],
}

#[derive(Clone, Default)]
pub struct TradeYear {
    /// Торговцев в последний день года, без учеников.
    pub traders: f64,
    /// Средний дневной доход торговца и остальных работающих. `None` – торговцев не было.
    pub trader_income: Option<f64>,
    pub other_income: f64,
    /// Стандартное отклонение логарифма цены между сёлами, среднее по товарам.
    pub spread: Option<f64>,
    /// Всё остальное – для отчёта.
    pub rows: Vec<(String, f64)>,
}

impl TradeYear {
    pub fn named(&self) -> Vec<(String, f64)> {
        let mut rows =
            vec![("traders".to_string(), self.traders), ("other_income".into(), self.other_income)];
        rows.extend(self.trader_income.map(|income| ("trader_income".to_string(), income)));
        rows.extend(self.spread.map(|spread| ("spread".to_string(), spread)));
        rows.extend(self.rows.iter().cloned());
        rows
    }
}

fn units(purchase: &Purchase) -> f64 {
    purchase.qty as f64 / 1000.0
}

impl TradeDiary {
    /// Вызывается каждый вечер.
    pub fn record(&mut self, world: &World) {
        if self.villages.is_empty() {
            self.sold = vec![Default::default(); world.village_count()];
            self.villages = vec![Default::default(); world.village_count()];
        }
        let professions = world.bot_professions();
        self.record_incomes(world);
        for purchase in world.purchases() {
            self.totals.spent += purchase.cost as f64;
            self.totals.lost_days +=
                purchase.road * if purchase.good.is_hired() { units(purchase) } else { 1.0 };
            let (from, to) = (usize::from(purchase.from), usize::from(purchase.to));
            let good = purchase.good as usize;
            let sold = &mut self.sold[from][good];
            sold.0 += purchase.cost as f64;
            sold.1 += units(purchase) * purchase.quality;
            let village = &mut self.villages[to][good];
            village.used += units(purchase);
            if from != to {
                village.fetched += units(purchase);
            } else if professions[purchase.seller] == Good::Trade {
                village.carried += units(purchase);
            }
        }
        for own in world.own_uses() {
            self.villages[usize::from(own.to)][own.good as usize].used += units(own);
        }
        for purchase in world.resales() {
            self.totals.resold += purchase.cost as f64;
            if let Some(place) = CARRIED.iter().position(|&good| good == purchase.good) {
                self.totals.resold_goods[place] += purchase.cost as f64;
            }
        }
        for trip in world.finished_trips() {
            let totals = &mut self.totals;
            totals.trips += 1.0;
            totals.lost_trips += f64::from(u8::from(trip.revenue < trip.paid));
            totals.abandoned += f64::from(u8::from(trip.abandoned));
            totals.paid += trip.paid;
            totals.revenue += trip.revenue;
            totals.trip_days += f64::from(trip.days);
            totals.trip_distance += world.village_distance(trip.from, trip.to);
            if let Some(place) = CARRIED.iter().position(|&good| good == trip.good) {
                totals.trips_with[place] += 1.0;
            }
        }
        if world.day().is_multiple_of(DAYS_PER_MONTH) {
            self.finish_month();
        }
        if world.day().is_multiple_of(DAYS_PER_YEAR) {
            self.finish_year(world);
        }
    }

    fn record_incomes(&mut self, world: &World) {
        for (bot, &profession) in world.bot_professions().iter().enumerate() {
            let hungry = f64::from(u8::from(world.is_hungry(bot)));
            self.totals.hungry_days += hungry;
            if world.is_training(bot) {
                continue;
            }
            let income = world.income_today(bot);
            let totals = &mut self.totals;
            if profession == Good::Trade {
                totals.trader_days += 1.0;
                totals.trader_income += income;
                totals.hungry_trader_days += hungry;
                let is_idle =
                    world.cart(bot).is_none_or(|cart| cart.cargo.is_none() && cart.heading.is_none());
                totals.idle_days += f64::from(u8::from(is_idle));
            } else {
                totals.other_days += 1.0;
                totals.other_income += income;
                self.villages[world.home_village(bot)][profession as usize].made += world.made_today(bot);
            }
        }
    }

    fn finish_month(&mut self) {
        for (place, &good) in CARRIED.iter().enumerate() {
            let sold =
                self.sold.iter().map(|village| village[good as usize]).filter(|&(_, units)| units > 0.0);
            let logs: Vec<f64> = sold.map(|(revenue, units)| (revenue / units).ln()).collect();
            self.totals.priced_villages[place] += logs.len() as f64 * 30.0 / f64::from(DAYS_PER_YEAR);
            if logs.len() >= MIN_VILLAGES {
                let spread = &mut self.totals.spread[place];
                *spread = (spread.0 + deviation(&logs), spread.1 + 1.0);
            }
        }
        self.sold.fill(Default::default());
    }

    fn finish_year(&mut self, world: &World) {
        let totals = std::mem::take(&mut self.totals);
        let villages = std::mem::replace(&mut self.villages, vec![Default::default(); world.village_count()]);
        let mut year = std::mem::take(&mut self.year);
        year.traders = f64::from(world.workers()[Good::Trade as usize]);
        year.trader_income = (totals.trader_days > 0.0).then_some(totals.trader_income / totals.trader_days);
        year.other_income = totals.other_income / totals.other_days.max(1.0);
        let spreads: Vec<f64> =
            totals.spread.iter().filter(|spread| spread.1 > 0.0).map(|spread| spread.0 / spread.1).collect();
        year.spread = (!spreads.is_empty()).then(|| mean(&spreads));
        let days = f64::from(DAYS_PER_YEAR);
        let bots = world.bot_professions().len() as f64;
        let share = |part: f64, whole: f64| if whole > 0.0 { part / whole } else { 0.0 };
        let mut add = |name: &str, value: f64| year.rows.push((name.to_string(), value));
        add("mean_traders", totals.trader_days / days);
        add("idle_traders", share(totals.idle_days, totals.trader_days));
        add("hungry_traders", share(totals.hungry_trader_days, totals.trader_days));
        add("hungry_who_trade", share(totals.hungry_trader_days, totals.hungry_days));
        add("resold", share(totals.resold, totals.spent));
        add("lost_days", totals.lost_days / days / bots);
        add("trips", totals.trips);
        add("lost_trips", share(totals.lost_trips, totals.trips));
        add("abandoned", share(totals.abandoned, totals.trips));
        add("markup", share(totals.revenue, totals.paid));
        add("trip_days", share(totals.trip_days, totals.trips));
        add("trip_distance", share(totals.trip_distance, totals.trips));
        for (place, &good) in CARRIED.iter().enumerate() {
            let key = good.key();
            let sum = |value: fn(&VillageGood) -> f64| -> f64 {
                villages.iter().map(|village| value(&village[good as usize])).sum()
            };
            add(&format!("trips_{key}"), share(totals.trips_with[place], totals.trips));
            add(&format!("resold_{key}"), share(totals.resold_goods[place], totals.resold));
            add(&format!("spread_{key}"), share(totals.spread[place].0, totals.spread[place].1));
            add(&format!("priced_{key}"), totals.priced_villages[place]);
            add(&format!("carried_{key}"), share(sum(|v| v.carried), sum(|v| v.used)));
            add(&format!("fetched_{key}"), share(sum(|v| v.fetched), sum(|v| v.used)));
            // Насколько сёла различаются выпуском и следуют ли они за землёй.
            let made: Vec<f64> = villages.iter().map(|village| village[good as usize].made).collect();
            let land: Vec<f64> = (0..villages.len()).map(|village| world.land(good, village)).collect();
            add(&format!("uneven_{key}"), share(deviation(&made), mean(&made)));
            if let Some(link) = correlation(&land, &made) {
                add(&format!("land_{key}"), link);
            }
        }
        self.add_wealth(world, &mut year);
        self.years.push(year);
    }

    /// Богатство сёл: средние деньги жителя.
    fn add_wealth(&self, world: &World, year: &mut TradeYear) {
        let mut money = vec![(0.0, 0.0); world.village_count()];
        for (bot, own) in world.bot_wealth().into_iter().enumerate() {
            let village = &mut money[world.home_village(bot)];
            *village = (village.0 + own as f64, village.1 + 1.0);
        }
        let money: Vec<f64> = money.iter().filter(|m| m.1 > 0.0).map(|m| m.0 / m.1).collect();
        year.rows.push(("village_gap".into(), deviation(&money) / mean(&money)));
        for (village, money) in money.iter().enumerate() {
            year.rows.push((format!("village_money_{village}"), *money));
            let land: f64 = CARRIED.iter().map(|&good| world.land(good, village)).sum();
            year.rows.push((format!("village_land_{village}"), land / CARRIED.len() as f64));
        }
    }

    pub fn finish(self) -> Vec<TradeYear> {
        self.years
    }
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

fn deviation(values: &[f64]) -> f64 {
    let mean = mean(values);
    (values.iter().map(|value| (value - mean).powi(2)).sum::<f64>() / values.len().max(1) as f64).sqrt()
}

/// `None` – один из рядов постоянный.
fn correlation(a: &[f64], b: &[f64]) -> Option<f64> {
    let spread = deviation(a) * deviation(b);
    let (mean_a, mean_b) = (mean(a), mean(b));
    let product = a.iter().zip(b).map(|(a, b)| (a - mean_a) * (b - mean_b)).sum::<f64>() / a.len() as f64;
    (spread > 0.0).then_some(product / spread)
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;

    fn years(change: fn(&mut WorldConfig)) -> Vec<TradeYear> {
        let mut config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        config.goods.food.initial_share = 0.6;
        config.goods.clothes.initial_share = 0.3;
        config.goods.trade.initial_share = 0.1;
        change(&mut config);
        let mut world = World::new(config).unwrap();
        let mut diary = TradeDiary::default();
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
            diary.record(&world);
        }
        diary.finish()
    }

    fn value(year: &TradeYear, name: &str) -> f64 {
        year.named().into_iter().find(|(key, _)| key == name).unwrap_or_else(|| panic!("нет {name}")).1
    }

    #[test]
    fn diary_counts_trips_and_resale() {
        let years = years(|_| {});
        assert_eq!(years.len(), 1);
        let year = &years[0];
        assert!(year.traders > 0.0 && year.trader_income.is_some() && year.spread.unwrap() > 0.0);
        assert!(value(year, "trips") > 0.0 && value(year, "resold") > 0.0);
        assert!((0.0..=1.0).contains(&value(year, "lost_trips")));
        assert!((0.0..=1.0).contains(&value(year, "hungry_who_trade")));
        assert!(value(year, "trip_distance") >= 8.0, "ближе соседнего села ехать некуда");
        let shares: f64 = CARRIED.iter().map(|good| value(year, &format!("trips_{}", good.key()))).sum();
        assert!((shares - 1.0).abs() < 1e-9);
    }

    #[test]
    fn one_market_has_neither_traders_nor_spread() {
        let years = years(|config| {
            let switches = &mut config.switches;
            (switches.distance, switches.land, switches.traders) = (false, false, false);
            config.goods.food.initial_share = 0.7;
            config.goods.trade.initial_share = 0.0;
        });
        assert!(years[0].traders == 0.0 && years[0].trader_income.is_none());
        assert_eq!(value(&years[0], "lost_days"), 0.0);
        assert_eq!(value(&years[0], "resold"), 0.0);
    }
}
