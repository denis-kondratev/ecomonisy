//! Почему бот не тратит больше. На мир не влияет, нужно только для отчётов.

use crate::choice::Shopper;
use crate::goods::{Qty, total_units};
use crate::needs::PERSONAL;
use crate::{Good, Money, World};

/// Что останавливает личные траты.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpendingStop {
    /// Копит на крупную вещь.
    Saving,
    /// Было бы на что тратить и дальше, но больше половины бюджета на сегодня уже ушло.
    Budget,
    /// На рынке осталось достаточно того, что стоит своей цены, но бот видит за день только нескольких продавцов.
    NotMet,
    /// Купил бы ещё, но нужного на рынке не хватило.
    EmptyMarket,
    /// Бюджет остался, а потратился бы, если бы не личный потолок.
    Ceiling,
    /// То же, если бы не бережливость.
    Frugality,
    /// Бюджет остался: всё, что ещё продаётся, стоит дороже, чем бот это ценит.
    TooDear,
}

impl SpendingStop {
    pub const ALL: [Self; 7] = [
        Self::Saving,
        Self::Budget,
        Self::NotMet,
        Self::EmptyMarket,
        Self::Ceiling,
        Self::Frugality,
        Self::TooDear,
    ];

    /// Имя в CSV.
    pub fn key(self) -> &'static str {
        match self {
            Self::Saving => "saving",
            Self::Budget => "budget",
            Self::NotMet => "not_met",
            Self::EmptyMarket => "empty_market",
            Self::Ceiling => "ceiling",
            Self::Frugality => "frugality",
            Self::TooDear => "too_dear",
        }
    }
}

/// Что осталось на полке к вечеру.
struct Leftover {
    price: f64,
    quality: f64,
    stock: Qty,
}

impl World {
    /// Вечером: что остановило каждого бота.
    pub fn spending_stops(&self) -> Vec<SpendingStop> {
        let shelves: [Vec<Leftover>; Good::COUNT] = Good::ALL.map(|good| self.evening_shelves(good));
        let mut spent = vec![0; self.bots.len()];
        for purchase in self.purchases.iter().filter(|purchase| purchase.good != Good::Tools) {
            spent[purchase.buyer] += purchase.cost;
        }
        let (mut unlimited, mut careless) = (self.clone(), self.clone());
        unlimited.set_desires(self.config.switches.reserve, false);
        careless.set_desires(false, false);
        let stop = |bot: usize| {
            let budget = self.personal_budget(bot) as f64;
            let left = budget - spent[bot] as f64;
            if self.bots.need_savings[bot].goal.is_some() {
                SpendingStop::Saving
            } else if left <= budget / 2.0 {
                SpendingStop::Budget
            } else if self.would_spend(bot, &shelves, true) >= left {
                SpendingStop::NotMet
            } else if self.would_spend(bot, &shelves, false) >= left {
                SpendingStop::EmptyMarket
            } else if unlimited.would_spend(bot, &shelves, false) >= left {
                SpendingStop::Ceiling
            } else if careless.would_spend(bot, &shelves, false) >= left {
                SpendingStop::Frugality
            } else {
                SpendingStop::TooDear
            }
        };
        (0..self.bots.len()).map(stop).collect()
    }

    /// Дневной бюджет бота на личные покупки.
    pub fn personal_budget(&self, bot: usize) -> Money {
        self.budget(bot, self.config.market.daily_share)
    }

    /// Время мастеров к вечеру пропадает: для него берём рыночную цену, а осталось его столько, сколько пропало.
    fn evening_shelves(&self, good: Good) -> Vec<Leftover> {
        if !self.is_available(good) {
            Vec::new()
        } else if good.is_service() {
            vec![Leftover {
                price: self.market_price(good),
                quality: 1.0,
                stock: self.goods.flows(good).lost,
            }]
        } else {
            let sellers = (0..self.bots.len()).filter(|&bot| self.has_goods(good, bot));
            let shelf = |bot| Leftover {
                price: self.price(good, bot),
                quality: self.goods.shop_quality(good, bot),
                stock: self.whole_lots(good, self.goods.shop(good, bot)),
            };
            sellers.map(shelf).collect()
        }
    }

    /// Сколько денег бот ещё отдал бы за то, что стоит своей цены. Еда не в счёт: её покупают столько, сколько
    /// съедают. `in_stock` – только за то, что осталось на полках.
    fn would_spend(&self, bot: usize, shelves: &[Vec<Leftover>; Good::COUNT], in_stock: bool) -> f64 {
        let pace = self.pace(bot, self.personal_budget(bot)) as f64;
        let limit = pace * self.config.market.max_saving_days;
        let shopper = Shopper { pace, limit, ..Shopper::plain(bot) };
        let on_good = |good: Good| {
            if good == Good::Phones && !self.is_ready_for_phone(bot) {
                return 0.0;
            }
            let (mut most, mut stock) = (0.0f64, 0i128);
            for shelf in shelves[good as usize].iter().filter(|shelf| shelf.price <= limit) {
                let wanted = self.worth_taking(good, &shopper, shelf.quality, shelf.price);
                if wanted >= self.lot(good) {
                    stock += i128::from(shelf.stock);
                    let taken = if in_stock { i128::from(wanted).min(stock) } else { i128::from(wanted) };
                    most = most.max(total_units(taken) * shelf.price);
                }
            }
            most
        };
        PERSONAL.into_iter().filter(|&good| good != Good::Food).map(on_good).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::UNIT;
    use crate::{Goods, Purchase};

    /// Один прилавок с простой одеждой и покупатель 0. Бюджет на день – 2000.
    fn world(price: f64) -> World {
        let mut config = default_config();
        config.population = 2;
        let switches = &mut config.switches;
        (switches.entertainment, switches.housing, switches.furniture) = (false, false, false);
        (switches.medicine, switches.lessons) = (false, false);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(2, [0; Good::COUNT]);
        world.goods.produce(Good::Clothes, 1, 100 * UNIT).unwrap();
        world.bots.price[Good::Clothes as usize][1] = price;
        world.bots.satisfaction[0].fill(1.0);
        world
    }

    #[test]
    fn stop_is_named_by_what_holds_the_buyer() {
        assert_eq!(world(300.0).spending_stops()[0], SpendingStop::NotMet);
        let mut spent = world(300.0);
        let (good, cost) = (Good::Clothes, 1500);
        let (from, to) = (0, 0);
        let bought = Purchase {
            good,
            buyer: 0,
            seller: 1,
            qty: UNIT,
            cost,
            quality: 1.0,
            fifth: 0,
            from,
            to,
            road: 0.0,
        };
        spent.purchases.push(bought);
        assert_eq!(spent.spending_stops()[0], SpendingStop::Budget);
        assert_eq!(world(1e9).spending_stops()[0], SpendingStop::TooDear);

        let mut modest = world(3000.0);
        modest.bots.desired_level[0] = 1.0;
        modest.set_desires(true, true);
        assert_eq!(modest.spending_stops()[0], SpendingStop::Ceiling);

        let mut saver = world(3000.0);
        saver.bots.need_savings[0].goal = Some(Good::Clothes);
        assert_eq!(saver.spending_stops()[0], SpendingStop::Saving);

        let mut empty = world(300.0);
        empty.goods.lose(Good::Clothes, 1, 99 * UNIT).unwrap();
        assert_eq!(empty.spending_stops()[0], SpendingStop::EmptyMarket);
    }
}
