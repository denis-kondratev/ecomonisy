//! Продавец на ощупь ищет выгодную цену (раздел 6 описания, «Как продавец ищет цену»).

use serde::{Deserialize, Serialize};

use crate::goods::{Qty, to_units};
use crate::pricing::Earnings;
use crate::rng::Purpose;
use crate::{Good, Money, World};

/// Что продавец узнал о своей цене с прошлого пересмотра.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct PriceSearch {
    days: u32,
    /// Сколько единиц бот успел бы сделать на продажу, работая полный день.
    wanted: f64,
    sold: Qty,
    revenue: Money,
    /// Что было до последнего изменения цены.
    before: Option<Before>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Before {
    price: f64,
    /// Качество товара, к которому относится цена.
    quality: f64,
    daily_revenue: f64,
    sold: Qty,
}

impl PriceSearch {
    pub fn record_sale(&mut self, qty: Qty, cost: Money) {
        self.sold += qty;
        self.revenue += cost;
    }

    /// Взятое себе на продажу не предназначалось.
    pub fn record_own_use(&mut self, qty: Qty) {
        self.wanted -= to_units(qty);
    }

    fn daily_revenue(&self) -> f64 {
        self.revenue as f64 / f64::from(self.days)
    }
}

impl World {
    /// Каждый пересматривает цену своего товара в свой день. Все видят цены, какими они были до пересмотра.
    pub(crate) fn search_prices(&mut self, earnings: &[Option<Earnings>; Good::COUNT]) {
        let sellers = self.sellers_by_trade();
        // На одном рынке видно всех конкурентов, а в селе – только своих.
        let mut neighbours: Vec<[Vec<usize>; Good::COUNT]> = Vec::new();
        if self.config.switches.distance {
            neighbours.resize(self.villages.count, Default::default());
            for good in Good::ALL {
                for &bot in &sellers[good as usize] {
                    neighbours[self.village(bot)][good as usize].push(bot);
                }
            }
        }
        let mut changes = Vec::new();
        for good in Good::ALL {
            for &bot in &sellers[good as usize] {
                let wanted = self.expected_sales(bot);
                let search = &mut self.bots.price_search[bot];
                search.days += 1;
                search.wanted += wanted;
                if self.is_price_review(bot, good) {
                    let seen = neighbours.get(self.village(bot)).unwrap_or(&sellers);
                    let rivals = self.rivals_price(bot, good, &seen[good as usize]);
                    let failed = self
                        .failed_change(bot)
                        .map(|before| before.price * self.goods.shop_quality(good, bot) / before.quality);
                    let price = self.price(good, bot);
                    let wished = failed.unwrap_or_else(|| price * (1.0 + self.price_step(bot, rivals)));
                    changes.push((bot, good, self.allowed_price(bot, wished, earnings), failed.is_some()));
                }
            }
        }
        for (bot, good, price, returned) in changes {
            let old = std::mem::replace(&mut self.bots.price[good as usize][bot], price);
            let (quality, is_settling) = (self.goods.shop_quality(good, bot), self.is_settling(bot));
            let search = &mut self.bots.price_search[bot];
            // Возврат – не новая проба: следующий пересмотр начинается с чистого листа.
            let before = (price != old && !returned && !is_settling).then(|| Before {
                price: old,
                quality,
                daily_revenue: search.daily_revenue(),
                sold: search.sold,
            });
            *search = PriceSearch { before, ..PriceSearch::default() };
        }
    }

    /// Мастера и торговцы, которые сейчас продают такой груз. Залежавшийся груз уже распродают по другому правилу.
    fn sellers_by_trade(&self) -> [Vec<usize>; Good::COUNT] {
        let mut sellers: [Vec<usize>; Good::COUNT] = Default::default();
        for bot in (0..self.bots.len()).filter(|&bot| !self.is_training(bot) && self.works_for_self(bot)) {
            let profession = self.bots.profession[bot];
            if profession != Good::Trade {
                sellers[profession as usize].push(bot);
            } else if let Some(good) = self.cargo_on_sale(bot)
                && !self.is_cargo_stale(bot)
            {
                sellers[good as usize].push(bot);
            }
        }
        sellers
    }

    /// Мастера со своим делом.
    pub(crate) fn masters_of(&self, good: Good) -> Vec<usize> {
        let works = |&bot: &usize| self.own_trade(bot) == Some(good) && !self.is_training(bot);
        (0..self.bots.len()).filter(works).collect()
    }

    /// Срок у каждого товара свой, день – у каждого продавца. По одной-двум штукам судить рано:
    /// тогда продавец ждёт следующего срока. Мастер по телефонам смотрит не на число продаж, ему хватает одной.
    fn is_price_review(&self, bot: usize, good: Good) -> bool {
        let config = &self.config.pricing.search;
        let period = *config.review_days.get(good);
        let search = &self.bots.price_search[bot];
        // Артист с концертами смотрит на кассу в вечер концерта: в остальные дни продаж и не могло быть.
        let is_time = if self.bots.show_every[bot] > 1 {
            self.bots.rehearsal_days[bot] == 0
        } else {
            (self.day + self.bots.price_day[bot]).is_multiple_of(period)
        };
        is_time
            && search.days >= period
            && (good == Good::Phones || self.has_enough_sales(bot) || self.waits_in_vain(bot))
            // Если продавать было нечего, покупатели ничего о цене не сказали.
            && (search.sold > 0 || self.has_goods(good, bot))
    }

    /// Товар давно лежит без единой продажи: ждать, пока их наберётся достаточно для суда о цене, бессмысленно.
    /// Без этого слабый мастер пересматривал цену раз в несколько месяцев и не успевал за дешевеющим рынком.
    fn waits_in_vain(&self, bot: usize) -> bool {
        self.config.switches.stale_review && self.lies_stale(self.product(bot), bot)
    }

    /// Хватает ли обычных продаж за срок, чтобы по их числу судить о цене.
    fn has_enough_sales(&self, bot: usize) -> bool {
        let config = &self.config.pricing.search;
        self.bots.price_search[bot].wanted * config.usual_sales >= config.min_sales
    }

    /// Делает ли мастер телефоны так редко, что число продаж ни о чём не говорит. С опытом и машинами он продаёт
    /// их десятками, и тогда ищет цену, как все.
    fn sells_rarely(&self, bot: usize) -> bool {
        self.bots.profession[bot] == Good::Phones
            && !(self.boost(Good::Phones, bot) > 1.0 && self.has_enough_sales(bot))
    }

    /// Средняя цена нескольких случайных конкурентов. `None` – конкурентов нет. Чужая вещь другого качества
    /// пересчитывается на своё: труд на неё растёт вместе с качеством.
    fn rivals_price(&self, bot: usize, good: Good, sellers: &[usize]) -> Option<f64> {
        let mut rng = self.rng(bot, Purpose::Rivals);
        let picks = (0..self.config.pricing.search.rivals).map(|_| sellers[rng.below(sellers.len())]);
        let own = self.goods.shop_quality(good, bot);
        let price = |rival| self.price(good, rival) * own / self.goods.shop_quality(good, rival);
        let prices: Vec<f64> = picks.filter(|&rival| rival != bot).map(price).collect();
        (!prices.is_empty()).then(|| prices.iter().sum::<f64>() / prices.len() as f64)
    }

    /// Последнее изменение цены, если после него выручка упала сильнее, чем бывает случайно.
    /// Телефон делают дольше срока пересмотра, поэтому месяц без выручки о цене ничего не говорит.
    fn failed_change(&self, bot: usize) -> Option<&Before> {
        if self.sells_rarely(bot) {
            return None;
        }
        let search = &self.bots.price_search[bot];
        search.before.as_ref().filter(|before| {
            let days = f64::from(search.days);
            let chance = self.noise(to_units(before.sold)) * before.price / days;
            search.daily_revenue() < before.daily_revenue - chance
        })
    }

    /// На какую долю продавец хочет изменить цену, судя по продажам и конкурентам.
    fn price_step(&self, bot: usize, rivals: Option<f64>) -> f64 {
        let config = &self.config.pricing.search;
        let search = &self.bots.price_search[bot];
        let price = self.price(self.product(bot), bot);
        let gap = rivals.map_or(0.0, |rivals| rivals / price - 1.0);
        let (hot, weak) = if self.sells_rarely(bot) {
            self.phone_demand(bot, search.sold)
        } else {
            let usual = search.wanted * config.usual_sales;
            let sold = to_units(search.sold);
            (sold > usual + self.noise(usual), sold < usual - self.noise(usual) || self.waits_in_vain(bot))
        };
        let step = if hot {
            config.step + config.rivals_pull * gap.max(0.0)
        } else if weak {
            -config.step + config.rivals_pull * gap.min(0.0)
        } else if self.shortfall(bot) > 0.0 {
            config.probe_step
        } else {
            0.0
        };
        let max_step = self.config.pricing.max_step;
        step.clamp(-max_step, max_step)
    }

    /// Насколько число продаж может отличаться от обычного просто случайно, в единицах товара.
    fn noise(&self, units: f64) -> f64 {
        self.config.pricing.search.noise * units.sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::{PriceRule, default_config, mixed_config};
    use crate::goods::basics;
    use crate::goods::{UNIT, to_qty};

    const PRICE: f64 = 1000.0;
    const PERIOD: u32 = 14;

    /// Все – портные с одинаковой ценой и товаром на складе, вечером у бота 0 пересмотр цены.
    /// За 14 дней он хотел продать 20 штук, значит, обычные продажи – 15 штук.
    fn world(sold: i64) -> World {
        let mut world = World::new(default_config()).unwrap();
        let config = &mut world.config;
        config.switches.cost_floor = false;
        config.pricing.rule = PriceRule::Search;
        config.pricing.search.review_days.clothes = PERIOD;
        config.pricing.search.usual_sales = 0.75;
        world.goods = Goods::new(world.bots.len(), basics(0, 0, 8 * UNIT));
        world.bots.profession.fill(Good::Clothes);
        for bot in 0..world.bots.len() {
            world.goods.produce(Good::Clothes, bot, 5 * UNIT).unwrap();
        }
        world.bots.price[Good::Clothes as usize].fill(PRICE);
        world.day = PERIOD;
        world.bots.price_day.fill(1);
        world.bots.price_day[0] = 0;
        report(&mut world, sold);
        // Бот доволен доходом, поэтому сам ничего не пробует.
        world.bots.income.fill(1e9);
        world
    }

    /// Бот 0 отработал срок и продал `sold` штук. Последний день добавит сам пересмотр.
    fn report(world: &mut World, sold: i64) {
        let last_day = world.full_output(0) * world.health(0);
        let search = &mut world.bots.price_search[0];
        search.days = PERIOD - 1;
        search.wanted = 20.0 - last_day;
        search.sold = sold * UNIT;
        search.revenue = (sold as f64 * world.bots.price[Good::Clothes as usize][0]) as Money;
    }

    fn review(world: &mut World) -> f64 {
        world.search_prices(&[None; Good::COUNT]);
        world.price(Good::Clothes, 0)
    }

    fn price_after(sold: i64) -> f64 {
        review(&mut world(sold))
    }

    #[test]
    fn hot_sales_raise_the_price_and_weak_sales_lower_it() {
        assert!(price_after(20) > PRICE);
        assert!(price_after(5) < PRICE);
        assert_eq!(price_after(15), PRICE, "обычные продажи");
    }

    /// Вещи продаются штуками: одна покупка больше или меньше ничего не значит.
    #[test]
    fn one_sale_does_not_move_the_price() {
        assert_eq!([14, 15, 16].map(price_after), [PRICE; 3]);
        let mut nervous = world(14);
        nervous.config.pricing.search.noise = 0.0;
        assert!(review(&mut nervous) < PRICE);
    }

    #[test]
    fn bot_short_of_its_goal_probes_a_small_rise() {
        let mut hungry_for_more = world(15);
        hungry_for_more.bots.income[0] = 0.0;
        let probed = review(&mut hungry_for_more);
        assert!(probed > PRICE && probed < price_after(20), "проба меньше обычного шага: {probed}");

        let mut without_goals = world(15);
        without_goals.bots.income[0] = 0.0;
        without_goals.config.switches.desired_income = false;
        assert_eq!(review(&mut without_goals), PRICE);
    }

    #[test]
    fn rivals_matter_in_both_directions() {
        let with_rivals = |sold: i64, rivals: f64| {
            let mut world = world(sold);
            world.bots.price[Good::Clothes as usize][1..].fill(rivals);
            review(&mut world)
        };
        assert!(with_rivals(20, PRICE * 1.02) > price_after(20), "соседи дороже – повышает смелее");
        assert_eq!(with_rivals(20, PRICE * 0.98), price_after(20));
        assert!(with_rivals(5, PRICE * 0.98) < price_after(5), "соседи дешевле – снижает сильнее");
        assert_eq!(with_rivals(5, PRICE * 1.02), price_after(5));

        let max_step = default_config().pricing.max_step;
        assert!((with_rivals(20, PRICE * 9.0) / PRICE - 1.0 - max_step).abs() < 1e-9);
        assert!((with_rivals(5, PRICE / 9.0) / PRICE - 1.0 + max_step).abs() < 1e-9);
    }

    /// Продавец видит несколько случайных конкурентов по своему товару, а не весь рынок и не себя.
    #[test]
    fn seller_sees_a_few_random_rivals() {
        let mut world = world(15);
        let sellers: Vec<usize> = (0..world.bots.len()).collect();
        let prices = &mut world.bots.price[Good::Clothes as usize];
        prices.iter_mut().zip(1..).for_each(|(price, i)| *price = f64::from(i));
        let seen = |world: &World| world.rivals_price(0, Good::Clothes, &sellers).unwrap();
        let (first, mean) = (seen(&world), 500.5);
        assert_ne!(first, mean);
        world.day += 1;
        assert_ne!(seen(&world), first, "каждый раз другие");
        assert_eq!(world.rivals_price(0, Good::Clothes, &[0]), None);
    }

    #[test]
    fn revenue_drop_returns_the_previous_price() {
        for (first, second) in [(20, 12), (5, 1)] {
            let mut world = world(first);
            let changed = review(&mut world);
            assert_ne!(changed, PRICE);
            let mut unlucky = world.clone();
            report(&mut unlucky, second);
            assert_eq!(review(&mut unlucky), PRICE, "после продажи {first} и {second}");
            // Возврат – не проба: возвращать дальше нечего.
            assert_eq!(unlucky.bots.price_search[0], PriceSearch::default());

            report(&mut world, first);
            assert_ne!(review(&mut world), PRICE, "выручка не упала");
        }
    }

    /// Выручка просела на одну покупку – это случайность, а не повод возвращаться.
    #[test]
    fn small_revenue_drop_is_ignored() {
        let mut world = world(20);
        let raised = review(&mut world);
        report(&mut world, 19);
        assert!(review(&mut world) > raised);
    }

    #[test]
    fn price_waits_for_goods_and_for_enough_sales() {
        let mut empty = world(0);
        empty.goods = Goods::new(empty.bots.len(), [0; Good::COUNT]);
        assert_eq!(review(&mut empty), PRICE, "продавать было нечего");

        let mut slow = world(0);
        slow.config.pricing.search.min_sales = 16.0;
        assert_eq!(review(&mut slow), PRICE, "обычные продажи – 15 штук, судить рано");
        assert_eq!(slow.bots.price_search[0].days, PERIOD, "наблюдения не пропадают");
    }

    /// Слабый мастер, у которого за срок и так не набралось бы продаж, не ждёт месяцами: залежалое дешевеет.
    #[test]
    fn stale_goods_get_cheaper_without_waiting_for_sales() {
        let after = |rule: bool, unsold_days: u32| {
            let mut world = world(0);
            world.config.switches.stale_review = rule;
            // Обычные продажи за срок – меньше десятой доли штуки.
            world.bots.price_search[0].wanted = 0.0;
            world.bots.talent[Good::Clothes as usize][0] = 0.3;
            world.bots.unsold_days[Good::Clothes as usize][0] = unsold_days;
            // Дохода не хватает: без правила такой мастер, если и пересмотрит цену, то поднимет её.
            world.bots.income[0] = 0.0;
            review(&mut world)
        };
        let stale = default_config().pricing.stale_days;
        assert!(after(true, stale) < PRICE);
        assert_eq!(after(true, stale - 1), PRICE, "ещё не залежалось");
        assert_eq!(after(false, 10 * stale), PRICE);
    }

    #[test]
    fn cost_floor_and_its_exceptions_stay() {
        let floor = |change: fn(&mut World)| {
            let mut world = world(5);
            world.config.switches.cost_floor = true;
            change(&mut world);
            // Себестоимость заведомо выше цены.
            let earnings = [Some(Earnings { income: 1e9, strength: 1.0 }); Good::COUNT];
            world.search_prices(&earnings);
            world.price(Good::Clothes, 0)
        };
        assert!(floor(|_| {}) > PRICE);
        assert!(
            floor(|w| w.bots.unsold_days[Good::Clothes as usize][0] = w.config.pricing.stale_days) < PRICE
        );
        assert!(floor(|w| w.config.pricing.food_reserve_days = 1e6) < PRICE);
    }

    /// Каждый товар пересматривают в своём ритме, а продавцы одного товара – в разные дни.
    #[test]
    fn review_rhythm_depends_on_the_good() {
        let mut config = mixed_config();
        config.switches.career_change = false;
        config.pricing.search.min_sales = 0.0;
        // Проба качества начинает наблюдения заново, а с концертами срок другой.
        (config.switches.quality, config.switches.concerts) = (false, false);
        let mut world = World::new(config).unwrap();
        let mut last = vec![0; world.bots.len()];
        let mut busiest = [0; Good::COUNT];
        let mut intervals: [Vec<u32>; Good::COUNT] = Default::default();
        for _ in 0..240 {
            world.step().unwrap();
            let mut today = [0; Good::COUNT];
            for (bot, last) in last.iter_mut().enumerate() {
                if world.bots.price_search[bot].days == 0 {
                    let good = world.bots.profession[bot] as usize;
                    if *last > 0 {
                        intervals[good].push(world.day - *last);
                    }
                    *last = world.day;
                    today[good] += 1;
                }
            }
            for (most, today) in busiest.iter_mut().zip(today) {
                *most = today.max(*most);
            }
        }
        for good in Good::ALL {
            let sellers = world.masters_of(good).len();
            // Начинают без артистов, а смена профессии выключена.
            if sellers == 0 {
                continue;
            }
            let period = *world.config.pricing.search.review_days.get(good);
            let intervals = &intervals[good as usize];
            assert!(intervals.iter().all(|days| days % period == 0), "{good:?}");
            assert!(intervals.iter().filter(|&&days| days == period).count() > intervals.len() / 2);
            let sellers = world.masters_of(good).len();
            assert!(busiest[good as usize] < sellers * 3 / period as usize, "{good:?}: все в один день");
        }
    }

    /// Наблюдения продавцов складываются в продажи всего рынка, а взятое себе в планы продаж не входит.
    #[test]
    fn observations_match_the_market() {
        let mut config = mixed_config();
        config.switches.career_change = false;
        config.pricing.search.min_sales = 1e6;
        config.switches.stale_review = false;
        let mut world = World::new(config).unwrap();
        let (mut sold, mut revenue) = (0, 0);
        for _ in 0..20 {
            world.step().unwrap();
            for sales in world.sales_today {
                sold += sales.qty;
                revenue += sales.revenue;
            }
        }
        let searches = &world.bots.price_search;
        assert!(sold > 0);
        assert_eq!(searches.iter().map(|search| i128::from(search.sold)).sum::<i128>(), sold);
        assert_eq!(searches.iter().map(|search| i128::from(search.revenue)).sum::<i128>(), revenue);

        let mut world = self::world(0);
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.bots.profession[0] = Good::Food;
        world.goods.produce(Good::Food, 0, to_qty(9.0)).unwrap();
        let before = world.bots.price_search[0].wanted;
        world.take_own_food().unwrap();
        let eaten = to_units(world.goods.own(Good::Food, 0));
        assert!(eaten > 0.0);
        assert!((before - eaten - world.bots.price_search[0].wanted).abs() < 1e-9);
    }

    #[test]
    fn old_rule_is_still_available() {
        let prices = |rule: PriceRule| {
            let mut world = world(15);
            world.config.pricing.rule = rule;
            world.update_prices(&[None; Good::COUNT]).unwrap();
            (0..world.bots.len()).filter(|&bot| world.price(Good::Clothes, bot) != PRICE).count()
        };
        assert_eq!(prices(PriceRule::Search), 0, "продажи обычные, а у остальных ещё не срок");
        assert_eq!(prices(PriceRule::Stock), 1000, "по остатку цену меняют все и каждый день");
    }

    /// Бот 0 – артист. За неделю он мог принять 140 зрителей.
    fn artist(sold: i64) -> World {
        let mut world = world(0);
        world.bots.profession.fill(Good::Shows);
        world.bots.talent[Good::Shows as usize].fill(1.0);
        world.bots.satisfaction[crate::needs::Need::Food as usize].fill(1.0);
        world.bots.price[Good::Shows as usize].fill(PRICE);
        world.config.pricing.search.review_days.shows = 7;
        world.day = 7;
        let search = &mut world.bots.price_search[0];
        search.days = 6;
        search.wanted = 120.0;
        search.sold = sold * UNIT;
        search.revenue = sold * PRICE as Money;
        world
    }

    #[test]
    fn full_house_raises_the_ticket_price_and_empty_one_lowers_it() {
        let price_after = |sold: i64| {
            let mut world = artist(sold);
            world.goods.produce(Good::Shows, 0, 20 * UNIT).unwrap();
            world.search_prices(&[None; Good::COUNT]);
            world.price(Good::Shows, 0)
        };
        assert!(price_after(140) > PRICE);
        assert_eq!(price_after(105), PRICE, "обычная неделя");
        assert!(price_after(30) < PRICE);
        assert!(price_after(0) < PRICE);
    }

    /// Правила про залежалый товар у услуг нет: ниже себестоимости артиста гонит только нужда.
    #[test]
    fn empty_house_is_not_stale_stock() {
        let price = |poor: bool| {
            let mut world = artist(0);
            world.config.switches.cost_floor = true;
            world.goods.produce(Good::Shows, 0, 20 * UNIT).unwrap();
            world.bots.unsold_days[Good::Shows as usize][0] = 100;
            if poor {
                world.config.pricing.food_reserve_days = 1e6;
            }
            world.search_prices(&[Some(Earnings { income: 1e9, strength: 1.0 }); Good::COUNT]);
            world.price(Good::Shows, 0)
        };
        assert!(price(false) > PRICE);
        assert!(price(true) < PRICE);
    }

    /// Мастер по телефонам смотрит на полку: раскупили – повышает, готовый телефон лежит месяц – снижает.
    #[test]
    fn phone_price_follows_the_shelf() {
        let price_after = |sold: i64, stock: i64, unsold_days: u32| {
            let mut world = world(0);
            world.bots.profession.fill(Good::Phones);
            world.bots.price[Good::Phones as usize].fill(PRICE);
            world.day = 30;
            world.goods.produce(Good::Phones, 0, stock * UNIT + 300).unwrap();
            world.bots.unsold_days[Good::Phones as usize][0] = unsold_days;
            let search = &mut world.bots.price_search[0];
            (search.days, search.sold) = (29, sold * UNIT);
            world.search_prices(&[None; Good::COUNT]);
            world.price(Good::Phones, 0)
        };
        let month = default_config().pricing.search.review_days.phones;
        assert!(price_after(1, 0, 0) > PRICE);
        assert!(price_after(0, 1, month) < PRICE);
        assert_eq!(price_after(0, 1, month - 1), PRICE, "только что доделал");
        assert_eq!(price_after(1, 1, 3), PRICE);
        assert_eq!(price_after(0, 0, 0), PRICE, "продавать было нечего");
    }

    /// Между концертами продаж нет, и это не повод снижать цену. Судят в вечер концерта.
    #[test]
    fn concert_price_is_reviewed_after_the_concert() {
        let mut world = artist(140);
        (world.bots.show_every[0], world.bots.rehearsal_days[0]) = (5, 2);
        world.goods.produce(Good::Shows, 0, UNIT).unwrap();
        world.search_prices(&[None; Good::COUNT]);
        assert_eq!(world.price(Good::Shows, 0), PRICE);
        world.bots.rehearsal_days[0] = 0;
        world.search_prices(&[None; Good::COUNT]);
        assert!(world.price(Good::Shows, 0) > PRICE);
    }

    /// Конкурент делает вещи втрое лучше и просит втрое больше – значит, просит столько же.
    #[test]
    fn rivals_are_compared_by_price_for_quality() {
        let mut world = world(5);
        for rival in 1..world.bots.len() {
            world.goods.produce_quality(Good::Clothes, rival, 1_000_000 * UNIT, 3.0).unwrap();
            world.bots.price[Good::Clothes as usize][rival] = 3.0 * PRICE;
        }
        assert!((review(&mut world) - price_after(5)).abs() < 0.01);
    }

    /// Качество сменилось во время наблюдений: вернуть надо не старую цену, а старую цену за качество.
    #[test]
    fn returned_price_follows_quality() {
        let mut world = world(20);
        review(&mut world);
        report(&mut world, 12);
        world.goods.lose(Good::Clothes, 0, 5 * UNIT).unwrap();
        world.goods.produce_quality(Good::Clothes, 0, 5 * UNIT, 2.0).unwrap();
        assert_eq!(review(&mut world), 2.0 * PRICE);
    }
}
