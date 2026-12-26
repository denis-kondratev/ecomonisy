//! Рынок: покупатель видит несколько случайных продавцов и берёт самое дешёвое (раздел 6 описания).

use crate::goods::{Qty, UNIT, to_units, total_units};
use crate::growth::Crowd;
use crate::rng::{Purpose, Rng};
use crate::{Good, Money, SimError, World};

/// Продажи одного товара.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Sales {
    // Сумма по всем ботам и дням месяца может не поместиться в 64 бита.
    pub qty: i128,
    pub revenue: i128,
}

impl Sales {
    /// Средняя цена единицы. `None` – продаж не было.
    pub fn average_price(self) -> Option<f64> {
        (self.qty > 0).then(|| self.revenue as f64 / total_units(self.qty))
    }
}

/// Торговый день: кто продаёт и что видит текущий покупатель.
pub(crate) struct Fair {
    sellers: [Vec<usize>; Good::COUNT],
    /// Те же продавцы с охватом. Пусто, если правило об охвате выключено.
    crowds: [Crowd; Good::COUNT],
    /// Предложения для текущего покупателя, от дешёвых к дорогим.
    offers: [Vec<usize>; Good::COUNT],
}

impl World {
    pub(crate) fn trade(&mut self) -> Result<(), SimError> {
        self.sales_today = Default::default();
        self.bots.sold_today.iter_mut().for_each(|sold| sold.fill(false));
        let mut fair = self.open_fair();
        for buyer in self.buyer_order() {
            let mut rng = self.rng(buyer, Purpose::Offers);
            self.go_shopping(buyer, &mut fair, &mut rng)?;
        }
        for good in Good::ALL {
            if let Some(price) = self.sales_today[good as usize].average_price() {
                self.market_price[good as usize] = price;
            }
        }
        Ok(())
    }

    pub(crate) fn open_fair(&self) -> Fair {
        let sellers = |good| (0..self.bots.len()).filter(|&bot| self.has_goods(good, bot)).collect();
        let sellers: [Vec<usize>; Good::COUNT] = Good::ALL.map(sellers);
        let crowds = Good::ALL.map(|good| self.crowd(&sellers[good as usize]));
        Fair { sellers, crowds, offers: Default::default() }
    }

    /// Каждый день новый порядок, иначе у первых по списку было бы постоянное преимущество.
    fn buyer_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.bots.len()).collect();
        let mut rng = self.rng(0, Purpose::MarketOrder);
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        order
    }

    pub(crate) fn price(&self, good: Good, seller: usize) -> f64 {
        self.bots.price[good as usize][seller]
    }

    /// Есть ли у бота что продать. Начатая вещь не продаётся.
    pub(crate) fn has_goods(&self, good: Good, bot: usize) -> bool {
        self.goods.shop(good, bot) >= self.lot(good)
    }

    /// Случайные продавцы, от дешёвых к дорогим. При равной цене порядок остаётся случайным.
    /// Продавцов с большим охватом покупатель встречает чаще.
    /// Возвращает лучшую цену, а без предложений или при своём товаре – рыночную.
    pub(crate) fn find_offers(&self, good: Good, buyer: usize, fair: &mut Fair, rng: &mut Rng) -> f64 {
        let sellers = &mut fair.sellers[good as usize];
        let crowd = &mut fair.crowds[good as usize];
        let by_reach = self.config.switches.reach;
        let offers = &mut fair.offers[good as usize];
        let limit = self.config.market.offers as usize;
        offers.clear();
        // Повторы, распроданные и сам покупатель расходуют попытки, поэтому берём их с запасом.
        for _ in 0..limit * 4 {
            let nobody = if by_reach { crowd.total() == 0 } else { sellers.is_empty() };
            if nobody || offers.len() == limit {
                break;
            }
            let pick =
                if by_reach { crowd.pick(rng.below_u64(crowd.total())) } else { rng.below(sellers.len()) };
            let seller = sellers[pick];
            if !self.has_goods(good, seller) {
                if by_reach {
                    crowd.remove(pick);
                } else {
                    sellers.swap_remove(pick);
                }
            } else if seller != buyer && !offers.contains(&seller) {
                offers.push(seller);
            }
        }
        offers.sort_by(|&a, &b| self.price(good, a).total_cmp(&self.price(good, b)));
        match offers.first() {
            Some(&cheapest) if !self.has_goods(good, buyer) => self.price(good, cheapest),
            _ => self.market_price[good as usize],
        }
    }

    /// Покупает у самых дешёвых, пока хватает бюджета и товара. Возвращает потраченную сумму.
    pub(crate) fn buy(
        &mut self,
        good: Good,
        buyer: usize,
        mut wanted: Qty,
        budget: Money,
        fair: &Fair,
    ) -> Result<Money, SimError> {
        let mut left = budget;
        for &seller in &fair.offers[good as usize] {
            let price = self.price(good, seller);
            let affordable = (left as f64 * UNIT as f64 / price) as Qty;
            let qty = self.whole_lots(good, wanted.min(affordable).min(self.goods.shop(good, seller)));
            if qty == 0 {
                break;
            }
            // Округляем вверх, чтобы малая покупка не стала бесплатной.
            let cost = ((price * to_units(qty)).ceil() as Money).min(left);
            self.ledger.transfer(self.bots.accounts[buyer], self.bots.accounts[seller], cost)?;
            self.goods.hand_over(good, seller, buyer, qty)?;
            let sales = &mut self.sales_today[good as usize];
            sales.qty += i128::from(qty);
            sales.revenue += i128::from(cost);
            self.bots.income_today[seller] += cost as f64;
            self.bots.sold_today[good as usize][seller] = true;
            if good == self.bots.profession[seller] {
                self.bots.price_search[seller].record_sale(qty, cost);
                self.bots.taken_today[seller] += qty;
            }
            wanted -= qty;
            left -= cost;
        }
        Ok(budget - left)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::needs::Need;

    /// Покупатель 0 и продавцы с единицей еды каждый. Личных запасов ни у кого нет.
    fn food_market(prices: &[f64]) -> World {
        let mut config = default_config();
        config.population = prices.len() as u32 + 1;
        config.initial_money.deviation = 0;
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.day = 1;
        for (seller, &price) in (1..).zip(prices) {
            world.goods.produce(Good::Food, seller, UNIT).unwrap();
            world.bots.price[Good::Food as usize][seller] = price;
        }
        world
    }

    fn visit(world: &mut World, buyer: usize) {
        let mut fair = world.open_fair();
        let mut rng = world.rng(buyer, Purpose::Offers);
        world.go_shopping(buyer, &mut fair, &mut rng).unwrap();
    }

    #[test]
    fn buyer_takes_cheapest_offers_first() {
        let mut world = food_market(&[300.0, 100.0, 200.0]);
        // Нужно три единицы, но бюджет ограничен долей денег.
        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        world.config.market.daily_share = 150.0 / world.money(0) as f64;
        visit(&mut world, 0);
        assert_eq!(world.goods.shop(Good::Food, 2), 0, "самое дешёвое раскуплено");
        assert_eq!(world.goods.shop(Good::Food, 3), 750, "на остаток куплена четверть по 200");
        assert_eq!(world.goods.shop(Good::Food, 1), UNIT, "дорогое не тронуто");
    }

    /// Начатая вещь не продаётся и не считается предложением, а еду можно взять любой долей.
    #[test]
    fn clothes_are_sold_only_in_whole_units() {
        let mut world = food_market(&[250.0, 250.0]);
        world.config.market.daily_share = 1.0;
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.goods.produce(Good::Clothes, 1, 2 * UNIT + 700).unwrap();
        world.goods.produce(Good::Clothes, 2, 900).unwrap();
        world.goods.produce(Good::Food, 1, 700).unwrap();
        visit(&mut world, 0);
        assert_eq!(world.goods.own(Good::Clothes, 0), 2 * UNIT);
        assert_eq!(world.goods.shop(Good::Clothes, 1), 700);
        assert_eq!(world.goods.shop(Good::Clothes, 2), 900);
        assert_eq!(world.goods.own(Good::Food, 0), 700);
    }

    #[test]
    fn scarce_food_is_shared_regardless_of_bot_index() {
        let mut world = food_market(&[500.0; 40]);
        let seller = 40;
        let start = world.money(0);
        for day in 1..=400 {
            world.day = day;
            world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
            // Каждый хочет три единицы, а на всех есть только шесть.
            world.goods.produce(Good::Food, seller, 6 * UNIT).unwrap();
            world.trade().unwrap();
        }
        let spent =
            |bots: std::ops::Range<usize>| -> Money { bots.map(|bot| start - world.money(bot)).sum() };
        let (first, second) = (spent(0..20) as f64, spent(20..40) as f64);
        assert!(first > 0.0 && (first / second - 1.0).abs() < 0.2, "{first} и {second}");
    }

    #[test]
    fn hungry_bot_spends_larger_share_on_food() {
        let spent = |satisfaction: f64| {
            let mut world = food_market(&[60_000.0, 60_000.0]);
            world.bots.satisfaction[Need::Food as usize][0] = satisfaction;
            let before = world.money(0);
            visit(&mut world, 0);
            (before - world.money(0)) as f64 / before as f64
        };
        let market = default_config().market;
        assert!((spent(1.0) - market.daily_share).abs() < 0.01);
        assert!((spent(0.0) - market.hungry_share).abs() < 0.01);
        assert!(spent(0.5) > spent(1.0) && spent(0.5) < spent(0.0));
    }
}
