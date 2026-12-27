//! Откуда деньги у богатейшей десятой части, на что она их тратит и что её держит, по годам.

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Purchase, World};

/// Богатейшая десятая часть и все остальные.
pub const GROUPS: [&str; 2] = ["rich", "others"];
const RICH_SHARE: f64 = 0.1;
/// С такой израсходованной доли бюджета считаем, что держит именно он.
const SPENT_OUT: f64 = 0.9;

/// Что мешает боту купить ещё одну вещь в гардероб.
const HOLDS: [&str; 4] = ["held_by_budget", "held_by_full_wardrobe", "held_by_price", "held_by_offers"];

/// Суммы за год. Деньги – в долях всех денег мира за день, остальное – в среднем на бота и день.
#[derive(Clone, Default)]
pub struct GroupYear {
    pub money: f64,
    /// Доля портных в группе.
    tailors: f64,
    bought: [f64; Good::COUNT],
    own: [f64; Good::COUNT],
    sold: [f64; Good::COUNT],
    /// Сколько из проданного купила богатейшая десятая часть.
    sold_to_rich: f64,
    budget_used: f64,
    wardrobe: f64,
    wardrobe_quality: f64,
    holds: [f64; HOLDS.len()],
}

/// Кому достаются траты богатейшей десятой части, за год. Доли – от всего, что она купила.
#[derive(Clone, Default)]
pub struct RichSellers {
    /// Сколько мастеров вместе получили 80% и какую долю получил первый.
    main: f64,
    first: f64,
    /// Доля, которую получили мастера из той же десятой части.
    rich: f64,
    /// Доля всех денег у богатейшей сотой части в конце года.
    hundredth: f64,
    /// Сколько ботов из десятой части год назад остались в ней.
    stayed: f64,
    /// Чистый приток денег в десятую часть, в долях всех денег за день: продажи минус покупки.
    inflow: f64,
    by_good: [f64; Good::COUNT],
}

/// Какую часть покупок должны вместе дать «главные» мастера, как в показателях мира.
const MAIN_SHARE: f64 = 0.8;

pub struct WealthDiary {
    is_rich: Vec<bool>,
    totals: [GroupYear; GROUPS.len()],
    morning: Vec<i64>,
    /// Богатейшие в начале года.
    was_rich: Vec<bool>,
    /// Сколько каждый мастер получил от богатейших и сколько они отдали за каждый товар.
    from_rich: Vec<f64>,
    from_rich_by_good: [f64; Good::COUNT],
    pub years: Vec<[GroupYear; GROUPS.len()]>,
    pub sellers: Vec<RichSellers>,
}

impl WealthDiary {
    pub fn new(world: &World) -> Self {
        let morning = world.bot_wealth();
        Self {
            is_rich: richest(&morning),
            totals: Default::default(),
            was_rich: richest(&morning),
            from_rich: vec![0.0; morning.len()],
            from_rich_by_good: Default::default(),
            morning,
            years: Vec::new(),
            sellers: Vec::new(),
        }
    }

    /// Вызывается каждый вечер. Группы – по деньгам на начало месяца.
    pub fn record(&mut self, world: &World) {
        let supply = self.morning.iter().map(|&money| money as f64).sum::<f64>().max(1.0);
        let is_rich = &self.is_rich;
        let group = |bot: usize| usize::from(!is_rich[bot]);
        let mut spent = vec![0.0; is_rich.len()];
        let personal = |purchase: &Purchase| purchase.good != Good::Tools;
        for purchase in world.purchases() {
            let (good, cost) = (purchase.good as usize, purchase.cost as f64);
            self.totals[group(purchase.buyer)].bought[good] += cost / supply;
            let seller = &mut self.totals[group(purchase.seller)];
            seller.sold[good] += cost / supply;
            seller.sold_to_rich += if is_rich[purchase.buyer] { cost / supply } else { 0.0 };
            spent[purchase.buyer] += if personal(purchase) { cost } else { 0.0 };
            if is_rich[purchase.buyer] {
                self.from_rich[purchase.seller] += cost / supply;
                self.from_rich_by_good[good] += cost / supply;
            }
        }
        for purchase in world.own_uses() {
            let cost = purchase.cost as f64;
            self.totals[group(purchase.buyer)].own[purchase.good as usize] += cost / supply;
            // Еду производитель ест сверх бюджета.
            spent[purchase.buyer] += if purchase.good == Good::Food { 0.0 } else { cost };
        }
        let (config, goods) = (world.config(), world.goods());
        let rich = is_rich.iter().filter(|&&rich| rich).count();
        for (bot, spent) in spent.into_iter().enumerate() {
            let place = group(bot);
            let bots = if place == 0 { rich } else { is_rich.len() - rich }.max(1) as f64;
            let totals = &mut self.totals[place];
            let money = self.morning[bot] as f64;
            let budget = money * config.market.daily_share;
            let used = if budget > 0.0 { (spent / budget).min(1.0) } else { 0.0 };
            // Вечером сегодняшний износ уже списан: таким бот увидит гардероб завтра.
            let clothes = goods.own(Good::Clothes, bot) as f64 / 1000.0;
            let empty = 1.0 - clothes / config.consumption.wardrobe;
            let worth = config.quality.clothes_worth * money * empty;
            totals.money += money / supply;
            totals.tailors += f64::from(u8::from(world.bot_professions()[bot] == Good::Clothes)) / bots;
            totals.budget_used += used / bots;
            totals.wardrobe += (1.0 - empty) / bots;
            totals.wardrobe_quality += goods.own_quality(Good::Clothes, bot) / bots;
            let hold = if used >= SPENT_OUT {
                0
            } else if config.consumption.wardrobe - clothes < 2.0 {
                1
            } else if worth <= world.market_price(Good::Clothes) {
                2
            } else {
                3
            };
            totals.holds[hold] += 1.0 / bots;
        }
        self.morning = world.bot_wealth();
        if world.day().is_multiple_of(DAYS_PER_MONTH) {
            self.is_rich = richest(&self.morning);
        }
        if world.day().is_multiple_of(DAYS_PER_YEAR) {
            let sellers = self.sum_up_sellers();
            self.sellers.push(sellers);
            self.years.push(std::mem::take(&mut self.totals));
        }
    }
}

impl WealthDiary {
    fn sum_up_sellers(&mut self) -> RichSellers {
        let mut received = std::mem::replace(&mut self.from_rich, vec![0.0; self.is_rich.len()]);
        received.sort_by(|a, b| b.total_cmp(a));
        let all = received.iter().sum::<f64>().max(f64::MIN_POSITIVE);
        let mut total = 0.0;
        let main = received.iter().take_while(|&&sum| {
            let missing = total < all * MAIN_SHARE;
            total += sum;
            missing
        });
        let main = main.count() as f64;
        let was_rich = std::mem::replace(&mut self.was_rich, self.is_rich.clone());
        let count = was_rich.iter().filter(|&&rich| rich).count().max(1) as f64;
        let stayed = was_rich.iter().zip(&self.is_rich).filter(|&(&was, &is)| was && is).count();
        let rich = &self.totals[0];
        let (sold, bought): (f64, f64) = (rich.sold.iter().sum(), rich.bought.iter().sum());
        RichSellers {
            main,
            first: received.first().map_or(0.0, |sum| sum / all),
            rich: rich.sold_to_rich / all,
            hundredth: {
                let mut money = self.morning.clone();
                money.sort_by_key(|&money| std::cmp::Reverse(money));
                let all: f64 = money.iter().map(|&money| money as f64).sum();
                let first = &money[..money.len().div_ceil(100)];
                first.iter().map(|&money| money as f64).sum::<f64>() / all.max(1.0)
            },
            stayed: stayed as f64 / count,
            inflow: (sold - bought) / f64::from(DAYS_PER_YEAR),
            by_good: std::mem::take(&mut self.from_rich_by_good).map(|sum| sum / all),
        }
    }
}

impl RichSellers {
    pub fn named(&self) -> Vec<(String, f64)> {
        let mut rows: Vec<(String, f64)> = [
            ("sellers_main", self.main),
            ("sellers_first", self.first),
            ("sellers_rich", self.rich),
            ("hundredth", self.hundredth),
            ("stayed", self.stayed),
            ("inflow", self.inflow),
        ]
        .map(|(name, value)| (name.to_string(), value))
        .to_vec();
        rows.extend(Good::ALL.map(|good| (format!("sellers_{}", good.key()), self.by_good[good as usize])));
        rows
    }
}

impl GroupYear {
    /// Все показатели с именами для таблицы, в среднем за день.
    pub fn named(&self) -> Vec<(String, f64)> {
        let mut rows: Vec<(String, f64)> = [
            ("money", self.money),
            ("tailors", self.tailors),
            ("sold_to_rich", self.sold_to_rich),
            ("budget_used", self.budget_used),
            ("wardrobe", self.wardrobe),
            ("wardrobe_quality", self.wardrobe_quality),
        ]
        .map(|(name, value)| (name.to_string(), value))
        .to_vec();
        for (kind, values) in [("bought", &self.bought), ("own", &self.own), ("sold", &self.sold)] {
            rows.extend(Good::ALL.map(|good| (format!("{kind}_{}", good.key()), values[good as usize])));
        }
        rows.extend(HOLDS.iter().zip(self.holds).map(|(name, value)| (name.to_string(), value)));
        rows.iter_mut().for_each(|(_, value)| *value /= f64::from(DAYS_PER_YEAR));
        rows
    }
}

fn richest(money: &[i64]) -> Vec<bool> {
    let mut order: Vec<usize> = (0..money.len()).collect();
    order.sort_by_key(|&bot| std::cmp::Reverse(money[bot]));
    let mut rich = vec![false; money.len()];
    let count = (money.len() as f64 * RICH_SHARE).ceil() as usize;
    order[..count].iter().for_each(|&bot| rich[bot] = true);
    rich
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;

    /// Каждая потраченная монета кому-то досталась, а группы вместе – весь мир.
    #[test]
    fn groups_add_up_to_the_world() {
        let config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
        let mut world = World::new(config).unwrap();
        let mut diary = WealthDiary::new(&world);
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
            diary.record(&world);
        }
        let [rich, others] = &diary.years[0];
        let sum = |value: fn(&GroupYear) -> f64| value(rich) + value(others);
        assert!((sum(|year| year.money) / 360.0 - 1.0).abs() < 1e-9);
        let (bought, sold) = (sum(|year| year.bought.iter().sum()), sum(|year| year.sold.iter().sum()));
        assert!(bought > 0.0 && (bought / sold - 1.0).abs() < 1e-9, "{bought} {sold}");
        assert!(sum(|year| year.own[Good::Clothes as usize]) > 0.0, "портные одеваются и в своё");
        for year in [rich, others] {
            assert!((year.holds.iter().sum::<f64>() / 360.0 - 1.0).abs() < 1e-9);
        }
        assert!(rich.money > others.money / 9.0);

        // Всё, что купили богатые, кто-то им продал.
        let sellers = &diary.sellers[0];
        assert!((sellers.by_good.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(sellers.main >= 1.0 && sellers.first <= 1.0 && sellers.rich <= 1.0);
        let flow = (rich.sold.iter().sum::<f64>() - rich.bought.iter().sum::<f64>()) / 360.0;
        assert!((sellers.inflow - flow).abs() < 1e-12);
        assert!(sellers.stayed > 0.0 && sellers.stayed <= 1.0);
    }

    #[test]
    fn richest_tenth_is_found_by_money() {
        let money: Vec<i64> = (0..20).map(|bot| (bot * 7) % 20).collect();
        let rich = richest(&money);
        let found: Vec<i64> =
            money.iter().zip(rich).filter(|(_, rich)| *rich).map(|(&money, _)| money).collect();
        assert_eq!(found.iter().sum::<i64>(), 19 + 18);
    }
}
