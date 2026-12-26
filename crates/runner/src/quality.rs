//! Кто что покупал в одном мире и сколько мастеров это сделали, по годам.

use std::collections::BTreeMap;

use economy_core::{DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Purchase, QualityStats, Tier, WEALTH_GROUPS, World};

/// До этого качества вещь простая: столько умеет и новичок. Со второго она вдвое полезнее простой.
const SIMPLE_BELOW: f64 = 2.0;
const FINE_FROM: f64 = 4.0;
/// Какую часть товара должны вместе делать «главные» мастера, как в показателях мира.
const MAIN_SHARE: f64 = 0.8;

#[derive(Default)]
pub struct QualityDiary {
    purchases: Vec<Purchase>,
    /// Работающие телефоны, которые сменили на лучшие.
    replaced: f64,
    homes: [Home; WEALTH_GROUPS],
    years: Vec<QualityYear>,
}

/// Как живёт пятая часть ботов, в среднем по концам месяцев. Размер дома – в долях обычного.
#[derive(Clone, Copy, Default)]
pub struct Home {
    pub size: f64,
    pub furniture: f64,
    /// Среднее по тем, у кого мебель есть.
    pub furniture_quality: f64,
    pub months: f64,
    pub furnished: f64,
}

/// Покупки за год.
#[derive(Clone, Default)]
pub struct QualityYear {
    /// Доля всех денег, которую тратят за день.
    pub turnover: f64,
    pub phones_replaced: f64,
    /// Всё потраченное каждой пятой частью ботов по деньгам, от бедных к богатым.
    pub fifth_spent: [f64; WEALTH_GROUPS],
    /// `None` – домов в этом мире нет.
    pub homes: Option<[Home; WEALTH_GROUPS]>,
    /// По ключу товара. Нет товара – его не покупали.
    pub goods: BTreeMap<&'static str, GoodYear>,
}

#[derive(Clone, Default)]
pub struct GoodYear {
    pub sold: f64,
    pub quality: f64,
    pub simple: Tier,
    pub fine: Tier,
    /// `None` – эта часть ботов ничего не купила.
    pub fifth_quality: [Option<f64>; WEALTH_GROUPS],
    pub fifth_price: [Option<f64>; WEALTH_GROUPS],
    pub fifth_sold: [f64; WEALTH_GROUPS],
    pub fifth_spent: [f64; WEALTH_GROUPS],
    /// Сколько мастеров продали 80% всех вещей, простых и дорогих, и какая это доля проданного.
    pub makers: u32,
    pub simple_makers: u32,
    pub fine_makers: u32,
    pub simple_share: f64,
    pub fine_share: f64,
}

impl QualityYear {
    pub fn of(&self, good: Good) -> Option<&GoodYear> {
        self.goods.get(good.key())
    }

    /// Все показатели с именами для таблицы.
    pub fn named(&self) -> Vec<(String, f64)> {
        let mut rows = vec![
            ("turnover".to_string(), self.turnover),
            ("phones_replaced".to_string(), self.phones_replaced),
        ];
        let fifths = |name: String, values: [Option<f64>; WEALTH_GROUPS]| {
            (1..).zip(values).filter_map(move |(fifth, value)| Some((format!("{name}{fifth}"), value?)))
        };
        rows.extend(fifths("spent_fifth".into(), self.fifth_spent.map(Some)));
        if let Some(homes) = &self.homes {
            rows.extend(fifths("home_fifth".into(), homes.map(|home| Some(home.size))));
            rows.extend(fifths("furniture_fifth".into(), homes.map(|home| Some(home.furniture))));
            rows.extend(fifths(
                "furniture_quality_fifth".into(),
                homes.map(|home| (home.furnished > 0.0).then_some(home.furniture_quality)),
            ));
        }
        for (key, good) in &self.goods {
            let plain = [
                ("sold", good.sold),
                ("quality", good.quality),
                ("low_quality", good.simple.quality),
                ("low_price", good.simple.price),
                ("high_quality", good.fine.quality),
                ("high_price", good.fine.price),
                ("makers", f64::from(good.makers)),
                ("simple_makers", f64::from(good.simple_makers)),
                ("fine_makers", f64::from(good.fine_makers)),
                ("simple_share", good.simple_share),
                ("fine_share", good.fine_share),
            ];
            rows.extend(plain.map(|(name, value)| (format!("{key}_{name}"), value)));
            rows.extend(fifths(format!("{key}_quality_fifth"), good.fifth_quality));
            rows.extend(fifths(format!("{key}_price_fifth"), good.fifth_price));
            rows.extend(fifths(format!("{key}_sold_fifth"), good.fifth_sold.map(Some)));
            rows.extend(fifths(format!("{key}_spent_fifth"), good.fifth_spent.map(Some)));
        }
        rows
    }
}

impl QualityDiary {
    /// Вызывается каждый вечер.
    pub fn record(&mut self, world: &World) {
        self.purchases.extend(world.purchases());
        self.replaced += world.goods().flows(Good::Phones).discarded as f64 / 1000.0;
        if world.day().is_multiple_of(DAYS_PER_MONTH) && world.is_available(Good::Housing) {
            self.visit_homes(world);
        }
        if world.day().is_multiple_of(DAYS_PER_YEAR) {
            let money: f64 = world.bot_money().iter().map(|&money| money as f64).sum();
            let mut year = summarize(&std::mem::take(&mut self.purchases), money);
            year.phones_replaced = std::mem::take(&mut self.replaced);
            year.homes = world.is_available(Good::Housing).then(|| {
                std::mem::take(&mut self.homes).map(|sum| Home {
                    size: sum.size / sum.months,
                    furniture: sum.furniture / sum.months,
                    furniture_quality: sum.furniture_quality / sum.furnished.max(1.0),
                    ..sum
                })
            });
            self.years.push(year);
        }
    }

    fn visit_homes(&mut self, world: &World) {
        let money = world.bot_money();
        let mut order: Vec<usize> = (0..money.len()).collect();
        order.sort_by_key(|&bot| money[bot]);
        for (place, &bot) in order.iter().enumerate() {
            let (view, home) = (world.bot(bot), &mut self.homes[place * WEALTH_GROUPS / order.len()]);
            home.size += view.home / world.config().housing.usual_size;
            home.furniture += view.furniture;
            home.months += 1.0;
            if view.furniture > 0.0 {
                home.furniture_quality += view.furniture_quality;
                home.furnished += 1.0;
            }
        }
    }

    pub fn finish(self) -> Vec<QualityYear> {
        self.years
    }
}

fn units(purchase: &Purchase) -> f64 {
    purchase.qty as f64 / 1000.0
}

fn summarize(purchases: &[Purchase], money: f64) -> QualityYear {
    let mut year = QualityYear::default();
    for purchase in purchases {
        year.fifth_spent[usize::from(purchase.fifth)] += purchase.cost as f64;
    }
    if money > 0.0 {
        year.turnover = year.fifth_spent.iter().sum::<f64>() / money / f64::from(DAYS_PER_YEAR);
    }
    for good in Good::ALL {
        let bought: Vec<Purchase> = purchases.iter().filter(|p| p.good == good).copied().collect();
        let Some(quality) = QualityStats::of(&bought) else {
            continue;
        };
        let mut item = GoodYear {
            sold: bought.iter().map(units).sum(),
            quality: quality.mean,
            simple: quality.simple,
            fine: quality.fine,
            fifth_quality: quality.fifths,
            ..GoodYear::default()
        };
        for purchase in &bought {
            let fifth = usize::from(purchase.fifth);
            item.fifth_sold[fifth] += units(purchase);
            item.fifth_spent[fifth] += purchase.cost as f64;
        }
        item.fifth_price = std::array::from_fn(|i| {
            (item.fifth_sold[i] > 0.0).then(|| item.fifth_spent[i] / item.fifth_sold[i])
        });
        (item.makers, _) = main_makers(&bought, |_| true);
        let (simple, fine);
        (item.simple_makers, simple) = main_makers(&bought, |quality| quality < SIMPLE_BELOW);
        (item.fine_makers, fine) = main_makers(&bought, |quality| quality >= FINE_FROM);
        (item.simple_share, item.fine_share) = (simple / item.sold, fine / item.sold);
        year.goods.insert(good.key(), item);
    }
    year
}

/// Сколько самых крупных мастеров вместе продали 80% подходящих вещей и сколько всего таких вещей.
fn main_makers(purchases: &[Purchase], suits: fn(f64) -> bool) -> (u32, f64) {
    let mut sold = Vec::new();
    for purchase in purchases.iter().filter(|purchase| suits(purchase.quality)) {
        if sold.len() <= purchase.seller {
            sold.resize(purchase.seller + 1, 0.0);
        }
        sold[purchase.seller] += units(purchase);
    }
    sold.retain(|&units| units > 0.0);
    sold.sort_by(|a, b| b.total_cmp(a));
    let all: f64 = sold.iter().sum();
    let mut total = 0.0;
    let count = sold.iter().take_while(|&&qty| {
        let missing = total < all * MAIN_SHARE;
        total += qty;
        missing
    });
    (count.count() as u32, all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn purchase(seller: usize, units: i64, cost: i64, quality: f64, fifth: u8) -> Purchase {
        Purchase { good: Good::Phones, buyer: 0, seller, qty: units * 1000, cost, quality, fifth }
    }

    #[test]
    fn year_shows_who_buys_what() {
        let purchases = [
            purchase(1, 8, 800, 1.0, 0),
            purchase(2, 1, 100, 1.0, 0),
            purchase(3, 1, 100, 1.0, 1),
            purchase(4, 10, 9000, 9.0, 4),
        ];
        let year = summarize(&purchases, 100_000.0);
        assert!((year.turnover - 0.1 / 360.0).abs() < 1e-12);
        let phones = year.of(Good::Phones).unwrap();
        assert_eq!((phones.sold, phones.quality), (20.0, 5.0));
        assert_eq!((phones.simple.quality, phones.fine.quality, phones.fine.price), (1.0, 9.0, 900.0));
        assert_eq!(phones.fifth_quality, [Some(1.0), Some(1.0), None, None, Some(9.0)]);
        assert_eq!((phones.makers, phones.simple_makers, phones.fine_makers), (2, 1, 1));
        assert_eq!((phones.simple_share, phones.fine_share), (0.5, 0.5));
        assert!(year.of(Good::Clothes).is_none());
        assert_eq!(year.named().iter().find(|(name, _)| name == "phones_price_fifth5").unwrap().1, 900.0);
    }
}
