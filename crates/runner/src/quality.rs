//! Кто что покупал в одном мире и сколько мастеров это сделали, по годам.

use std::collections::BTreeMap;

use economy_core::{
    DAYS_PER_MONTH, DAYS_PER_YEAR, Good, PhoneReason, Purchase, QualityStats, Tier, WEALTH_GROUPS, World,
};

/// До этого качества вещь простая: столько умеет и новичок. Со второго она вдвое полезнее простой.
const SIMPLE_BELOW: f64 = 2.0;
const FINE_FROM: f64 = 4.0;
/// Какую часть товара должны вместе делать «главные» мастера, как в показателях мира.
const MAIN_SHARE: f64 = 0.8;

#[derive(Default)]
pub struct QualityDiary {
    /// По товарам, за год. Место под них не освобождаем: выделять его заново каждый год долго.
    purchases: [Vec<Purchase>; Good::COUNT],
    /// Работающие телефоны, которые сменили на лучшие.
    replaced: f64,
    homes: [Home; WEALTH_GROUPS],
    phones: [PhoneGroup; WEALTH_GROUPS],
    barriers: bool,
    years: Vec<QualityYear>,
}

/// Телефоны пятой части ботов: у кого есть, а у кого нет и почему. Суммы по концам месяцев.
#[derive(Clone, Copy, Default)]
pub struct PhoneGroup {
    months: f64,
    owners: f64,
    without: f64,
    reasons: [f64; PhoneReason::ALL.len()],
    /// На что копят те, у кого телефона нет.
    goals: [f64; Good::COUNT],
    pace: f64,
    cheapest: f64,
    want: f64,
    /// Телефоны, которые есть в последний день года.
    last_owners: f64,
    last_quality: f64,
}

impl PhoneGroup {
    /// Среднее качество телефонов, которыми группа владеет в конце года.
    pub fn owned_quality(&self) -> Option<f64> {
        (self.last_owners > 0.0).then_some(self.last_quality / self.last_owners)
    }

    #[cfg(test)]
    pub fn owning(quality: Option<f64>) -> Self {
        let (last_owners, last_quality) = quality.map_or((0.0, 0.0), |quality| (1.0, quality));
        Self { last_owners, last_quality, ..Self::default() }
    }

    /// Доли – от всех ботов группы.
    fn named(&self) -> Vec<(String, f64)> {
        let share = |sum: f64| sum / self.months.max(1.0);
        let mut rows = vec![("phone_owners".to_string(), share(self.owners))];
        rows.extend(self.owned_quality().map(|quality| ("phone_own_quality".to_string(), quality)));
        if self.without > 0.0 {
            // Сколько дней копить на самый дешёвый телефон, если откладывать всё, что можно.
            rows.push(("nophone_days".to_string(), self.cheapest / self.pace.max(1.0)));
            rows.push(("nophone_pace".to_string(), self.pace / self.without));
            rows.push(("nophone_cheapest".to_string(), self.cheapest / self.without));
            rows.push(("nophone_want".to_string(), self.want / self.without));
        }
        let reasons = PhoneReason::ALL.iter().zip(self.reasons);
        rows.extend(reasons.map(|(reason, sum)| (format!("nophone_{}", reason.key()), share(sum))));
        let goals = Good::ALL.iter().zip(self.goals).filter(|(good, _)| good.has_quality());
        rows.extend(goals.map(|(good, sum)| (format!("nophone_goal_{}", good.key()), share(sum))));
        rows
    }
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
    /// `None` – телефонов в этом мире ещё нет.
    pub phones: Option<[PhoneGroup; WEALTH_GROUPS]>,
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
        for (fifth, group) in (1..).zip(self.phones.iter().flatten()) {
            rows.extend(
                group.named().into_iter().map(|(name, value)| (format!("{name}_fifth{fifth}"), value)),
            );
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
    /// `barriers` – разбирать ли, почему у бота нет телефона. Это заметно замедляет прогон.
    pub fn new(barriers: bool) -> Self {
        Self { barriers, ..Self::default() }
    }

    /// Вызывается каждый вечер.
    pub fn record(&mut self, world: &World) {
        for purchase in world.purchases() {
            self.purchases[purchase.good as usize].push(*purchase);
        }
        self.replaced += world.goods().flows(Good::Phones).discarded as f64 / 1000.0;
        if world.day().is_multiple_of(DAYS_PER_MONTH) && world.is_available(Good::Housing) {
            self.visit_homes(world);
        }
        if world.day().is_multiple_of(DAYS_PER_MONTH) && world.is_available(Good::Phones) {
            self.visit_phones(world);
        }
        if world.day().is_multiple_of(DAYS_PER_YEAR) {
            let money: f64 = world.bot_wealth().iter().map(|&money| money as f64).sum();
            let mut year = summarize(&self.purchases, money);
            self.purchases.iter_mut().for_each(Vec::clear);
            year.phones_replaced = std::mem::take(&mut self.replaced);
            year.homes = world.is_available(Good::Housing).then(|| {
                std::mem::take(&mut self.homes).map(|sum| Home {
                    size: sum.size / sum.months,
                    furniture: sum.furniture / sum.months,
                    furniture_quality: sum.furniture_quality / sum.furnished.max(1.0),
                    ..sum
                })
            });
            year.phones = world.is_available(Good::Phones).then(|| std::mem::take(&mut self.phones));
            self.years.push(year);
        }
    }

    fn visit_phones(&mut self, world: &World) {
        let offers = if self.barriers { world.phone_offers() } else { Vec::new() };
        let is_last = world.day().is_multiple_of(DAYS_PER_YEAR);
        for (fifth, bot) in by_fifths(world) {
            let group = &mut self.phones[fifth];
            group.months += 1.0;
            if world.has_phone(bot) {
                group.owners += 1.0;
                if is_last {
                    group.last_owners += 1.0;
                    group.last_quality += world.bot(bot).phone_quality;
                }
                continue;
            }
            group.without += 1.0;
            if !self.barriers {
                continue;
            }
            let Some(barrier) = world.phone_barrier(bot, &offers) else {
                continue;
            };
            group.reasons[barrier.reason as usize] += 1.0;
            if let Some(goal) = barrier.goal {
                group.goals[goal as usize] += 1.0;
            }
            group.pace += barrier.pace as f64;
            group.cheapest += barrier.cheapest.unwrap_or(world.market_price(Good::Phones));
            group.want += barrier.want;
        }
    }

    fn visit_homes(&mut self, world: &World) {
        for (fifth, bot) in by_fifths(world) {
            let (view, home) = (world.bot(bot), &mut self.homes[fifth]);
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

/// Все боты от бедных к богатым, с номером своей пятой части.
fn by_fifths(world: &World) -> impl Iterator<Item = (usize, usize)> {
    let money = world.bot_wealth();
    let mut order: Vec<usize> = (0..money.len()).collect();
    order.sort_by_key(|&bot| money[bot]);
    let count = order.len();
    order.into_iter().enumerate().map(move |(place, bot)| (place * WEALTH_GROUPS / count, bot))
}

fn units(purchase: &Purchase) -> f64 {
    purchase.qty as f64 / 1000.0
}

fn summarize(purchases: &[Vec<Purchase>; Good::COUNT], money: f64) -> QualityYear {
    let mut year = QualityYear::default();
    for purchase in purchases.iter().flatten() {
        year.fifth_spent[usize::from(purchase.fifth)] += purchase.cost as f64;
    }
    if money > 0.0 {
        year.turnover = year.fifth_spent.iter().sum::<f64>() / money / f64::from(DAYS_PER_YEAR);
    }
    for (good, bought) in Good::ALL.into_iter().zip(purchases) {
        let Some(quality) = QualityStats::of(bought) else {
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
        for purchase in bought {
            let fifth = usize::from(purchase.fifth);
            item.fifth_sold[fifth] += units(purchase);
            item.fifth_spent[fifth] += purchase.cost as f64;
        }
        item.fifth_price = std::array::from_fn(|i| {
            (item.fifth_sold[i] > 0.0).then(|| item.fifth_spent[i] / item.fifth_sold[i])
        });
        (item.makers, _) = main_makers(bought, |_| true);
        let (simple, fine);
        (item.simple_makers, simple) = main_makers(bought, |quality| quality < SIMPLE_BELOW);
        (item.fine_makers, fine) = main_makers(bought, |quality| quality >= FINE_FROM);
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

    fn by_good(purchases: &[Purchase]) -> [Vec<Purchase>; Good::COUNT] {
        Good::ALL.map(|good| purchases.iter().filter(|p| p.good == good).copied().collect())
    }

    fn purchase(seller: usize, units: i64, cost: i64, quality: f64, fifth: u8) -> Purchase {
        Purchase {
            good: Good::Phones,
            buyer: 0,
            seller,
            qty: units * 1000,
            cost,
            quality,
            fifth,
            from: 0,
            to: 0,
            road: 0.0,
        }
    }

    #[test]
    fn year_shows_who_buys_what() {
        let purchases = [
            purchase(1, 8, 800, 1.0, 0),
            purchase(2, 1, 100, 1.0, 0),
            purchase(3, 1, 100, 1.0, 1),
            purchase(4, 10, 9000, 9.0, 4),
        ];
        let year = summarize(&by_good(&purchases), 100_000.0);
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
