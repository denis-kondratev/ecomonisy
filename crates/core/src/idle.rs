//! Почему бот не тратит больше. На мир не влияет, нужно только для отчётов.

use crate::choice::Shopper;
use crate::needs::PERSONAL;
use crate::{Good, Money, World};

/// Что останавливает личные траты.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpendingStop {
    /// Копит на крупную вещь.
    Saving,
    /// На рынке есть вещь, которая стоит своих денег, но бюджет на сегодня кончился.
    Budget,
    /// Такая вещь нашлась бы, если бы не личный потолок.
    Ceiling,
    /// То же, если бы не бережливость.
    Frugality,
    /// Всё, что продаётся, стоит дороже, чем бот это ценит.
    TooDear,
    /// Вещей на рынке нет совсем.
    EmptyMarket,
}

impl SpendingStop {
    pub const ALL: [Self; 6] =
        [Self::Saving, Self::Budget, Self::Ceiling, Self::Frugality, Self::TooDear, Self::EmptyMarket];

    /// Имя в CSV.
    pub fn key(self) -> &'static str {
        match self {
            Self::Saving => "saving",
            Self::Budget => "budget",
            Self::Ceiling => "ceiling",
            Self::Frugality => "frugality",
            Self::TooDear => "too_dear",
            Self::EmptyMarket => "empty_market",
        }
    }
}

impl World {
    /// Вечером: что остановило каждого бота.
    pub fn spending_stops(&self) -> Vec<SpendingStop> {
        let offers: [Vec<(f64, f64)>; Good::COUNT] = Good::ALL.map(|good| self.evening_offers(good));
        let (mut unlimited, mut careless) = (self.clone(), self.clone());
        unlimited.set_desires(self.config.switches.reserve, false);
        careless.set_desires(false, false);
        let is_empty = Good::ALL.iter().all(|good| good.is_service() || offers[*good as usize].is_empty());
        let stop = |bot: usize| {
            if self.bots.need_savings[bot].goal.is_some() {
                SpendingStop::Saving
            } else if self.wants_something(bot, &offers) {
                SpendingStop::Budget
            } else if unlimited.wants_something(bot, &offers) {
                SpendingStop::Ceiling
            } else if careless.wants_something(bot, &offers) {
                SpendingStop::Frugality
            } else if is_empty {
                SpendingStop::EmptyMarket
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

    /// Цена и качество всего, что осталось на полках. Время мастеров к вечеру пропадает, для него берём рыночную цену.
    fn evening_offers(&self, good: Good) -> Vec<(f64, f64)> {
        if !self.is_available(good) {
            Vec::new()
        } else if good.is_service() {
            vec![(self.market_price(good), 1.0)]
        } else {
            let sellers = (0..self.bots.len()).filter(|&bot| self.has_goods(good, bot));
            sellers.map(|bot| (self.price(good, bot), self.goods.shop_quality(good, bot))).collect()
        }
    }

    /// Стоит ли хоть что-то из предложений своих денег. Еда не в счёт: её покупают столько, сколько съедают.
    fn wants_something(&self, bot: usize, offers: &[Vec<(f64, f64)>; Good::COUNT]) -> bool {
        let usual = self.personal_budget(bot);
        let pace = self.pace(bot, usual) as f64;
        let limit = pace * self.config.market.max_saving_days;
        let shopper = Shopper { pace, limit, ..Shopper::plain(bot) };
        PERSONAL.into_iter().filter(|&good| good != Good::Food).any(|good| {
            if good == Good::Phones && !self.is_ready_for_phone(bot) {
                return false;
            }
            offers[good as usize].iter().any(|&(price, quality)| {
                price <= limit && self.worth_taking(good, &shopper, quality, price) >= self.lot(good)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::goods::UNIT;

    /// Один прилавок с простой одеждой и покупатель 0.
    fn world(price: f64) -> World {
        let mut config = default_config();
        config.population = 2;
        let switches = &mut config.switches;
        (switches.entertainment, switches.housing, switches.furniture) = (false, false, false);
        (switches.medicine, switches.lessons) = (false, false);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(2, [0; Good::COUNT]);
        world.goods.produce(Good::Clothes, 1, UNIT).unwrap();
        world.bots.price[Good::Clothes as usize][1] = price;
        world
    }

    #[test]
    fn stop_is_named_by_what_holds_the_buyer() {
        assert_eq!(world(3000.0).spending_stops()[0], SpendingStop::Budget);
        assert_eq!(world(1e9).spending_stops()[0], SpendingStop::TooDear);

        let mut modest = world(3000.0);
        modest.bots.desired_level[0] = 1.0;
        modest.set_desires(true, true);
        assert_eq!(modest.spending_stops()[0], SpendingStop::Ceiling);

        let mut saver = world(3000.0);
        saver.bots.need_savings[0].goal = Some(Good::Clothes);
        assert_eq!(saver.spending_stops()[0], SpendingStop::Saving);

        let mut empty = world(3000.0);
        empty.goods.lose(Good::Clothes, 1, UNIT).unwrap();
        assert_eq!(empty.spending_stops()[0], SpendingStop::EmptyMarket);
    }
}
