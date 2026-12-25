//! Потребление, удовлетворённость и натуральное хозяйство (раздел 4 описания).

use crate::goods::{Qty, to_qty, to_units};
use crate::{Good, SimError, World};

/// Товары, которые закрывают потребности бота.
pub(crate) const NEEDS: [Good; 2] = [Good::Food, Good::Clothes];

impl World {
    /// Производитель сначала берёт свой товар, в том числе остатки от прошлой профессии,
    /// а продаёт остальное.
    pub(crate) fn take_own_goods(&mut self) -> Result<(), SimError> {
        for bot in 0..self.bots.len() {
            for good in Good::ALL {
                if self.goods.shop(good, bot) > 0 {
                    self.take_own(good, bot)?;
                }
            }
        }
        Ok(())
    }

    fn take_own(&mut self, good: Good, bot: usize) -> Result<(), SimError> {
        let price = self.market_price[good as usize];
        let affordable = to_qty(self.money(bot) as f64 * self.spending_share(good, bot) / price);
        let wanted = match good {
            Good::Food => self.wanted(good, bot),
            // Одежду и инструменты бот берёт на ту же сумму, что потратил бы на рынке.
            // Иначе голодный портной складывал бы всё в гардероб и оставался без денег на еду.
            Good::Clothes => self.wanted(good, bot).min(affordable),
            Good::Tools => self.profitable_tools(bot, price).min(affordable),
        };
        let qty = wanted.min(self.goods.shop(good, bot));
        self.goods.hand_over(good, bot, bot, qty)?;
        if good != Good::Tools {
            // Свой товар – тоже доход, иначе фермер казался бы беднее, чем он есть.
            // Инструменты – вложение: прокормиться ими нельзя.
            self.bots.income_today[bot] += to_units(qty) * price;
        }
        Ok(())
    }

    /// Сколько не хватает до желаемого личного запаса.
    pub(crate) fn wanted(&self, good: Good, bot: usize) -> Qty {
        let consumption = &self.config.consumption;
        let target = match good {
            Good::Food => to_qty(consumption.food_per_day * consumption.food_stock_days),
            Good::Clothes => to_qty(consumption.wardrobe),
            Good::Tools => 0,
        };
        (target - self.goods.own(good, bot)).max(0)
    }

    /// Насколько бот сыт: 0 – сильный голод, 1 – голод не мешает.
    pub(crate) fn satiety(&self, bot: usize) -> f64 {
        let food = self.bots.satisfaction[Good::Food as usize][bot];
        (food / self.config.needs.hunger_threshold).clamp(0.0, 1.0)
    }

    pub(crate) fn consume(&mut self) -> Result<(), SimError> {
        let consumption = self.config.consumption.clone();
        let daily_food = to_qty(consumption.food_per_day);
        let wardrobe = to_qty(consumption.wardrobe);
        for bot in 0..self.bots.len() {
            self.forage_if_destitute(bot)?;

            let eaten = self.goods.own(Good::Food, bot).min(daily_food);
            self.goods.consume(Good::Food, bot, eaten)?;
            self.satisfy(Good::Food, bot, eaten as f64 / daily_food as f64);

            let clothes = self.goods.own(Good::Clothes, bot);
            self.satisfy(Good::Clothes, bot, (clothes as f64 / wardrobe as f64).min(1.0));
            let worn = ((clothes as f64 * consumption.clothes_wear).ceil() as Qty).min(clothes);
            self.goods.wear(Good::Clothes, bot, worn)?;
        }
        Ok(())
    }

    /// Удовлетворённость убывает каждый день и растёт от потребления. `share` – доля от нормы.
    fn satisfy(&mut self, good: Good, bot: usize, share: f64) {
        let need = self.config.needs.get(good);
        let value = &mut self.bots.satisfaction[good as usize][bot];
        *value = (*value - need.decay + need.effect * share).clamp(0.0, 1.0);
    }

    /// Бот без еды и денег добывает минимум сам.
    fn forage_if_destitute(&mut self, bot: usize) -> Result<(), SimError> {
        let missing = to_qty(self.config.consumption.subsistence_food) - self.goods.own(Good::Food, bot);
        if !self.config.switches.subsistence || missing <= 0 {
            return Ok(());
        }
        let cost = to_units(missing) * self.market_price[Good::Food as usize];
        if (self.money(bot) as f64) < cost {
            self.goods.forage(Good::Food, bot, missing)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::goods::UNIT;

    fn world(money: i64, food: Qty) -> World {
        let mut config = default_config();
        config.initial_money.mean = money;
        config.initial_money.deviation = 0;
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(world.bots.len(), [food, 0, 0]);
        world
    }

    #[test]
    fn destitute_bot_gets_minimum_food() {
        let mut world = world(0, 0);
        world.consume().unwrap();
        world.goods.verify().unwrap();
        let minimum = to_qty(world.config.consumption.subsistence_food);
        let flows = world.goods.flows(Good::Food);
        assert_eq!(flows.foraged, minimum * world.bots.len() as Qty);
        assert_eq!(flows.consumed, flows.foraged);
        assert_eq!(flows.produced, 0);
    }

    #[test]
    fn subsistence_needs_poverty_and_the_switch() {
        for (money, food, enabled) in [(0, 5 * UNIT, true), (1_000_000, 0, true), (0, 0, false)] {
            let mut world = world(money, food);
            world.config.switches.subsistence = enabled;
            world.consume().unwrap();
            assert_eq!(world.goods.flows(Good::Food).foraged, 0, "{money} {food} {enabled}");
        }
    }

    #[test]
    fn satisfaction_follows_consumption() {
        let mut fed = world(0, 100 * UNIT);
        let mut starving = world(0, 0);
        starving.config.switches.subsistence = false;
        for _ in 0..30 {
            fed.consume().unwrap();
            starving.consume().unwrap();
        }
        assert_eq!(fed.satiety(0), 1.0);
        assert_eq!(starving.satiety(0), 0.0);
        assert_eq!(fed.goods.own(Good::Food, 0), 70 * UNIT);
    }

    #[test]
    fn producer_keeps_what_it_needs() {
        let mut world = world(0, 0);
        let farmer = world.bots.profession.iter().position(|&p| p == Good::Food).unwrap();
        world.goods.produce(Good::Food, farmer, 100 * UNIT).unwrap();
        world.take_own_goods().unwrap();
        let config = &world.config.consumption;
        assert_eq!(world.goods.own(Good::Food, farmer), to_qty(config.food_per_day * config.food_stock_days));
        assert_eq!(world.wanted(Good::Food, farmer), 0);
    }

    /// Иначе бот без денег складывал бы всю одежду в гардероб и голодал.
    #[test]
    fn poor_tailor_sells_clothes_and_rich_one_keeps_some() {
        let kept = |money: i64| {
            let mut world = world(money, 0);
            let tailor = world.bots.profession.iter().position(|&p| p == Good::Clothes).unwrap();
            world.goods.produce(Good::Clothes, tailor, 100 * UNIT).unwrap();
            world.take_own_goods().unwrap();
            (world.goods.own(Good::Clothes, tailor), world.bots.income_today[tailor])
        };
        assert_eq!(kept(0), (0, 0.0));
        let (qty, income) = kept(10_000_000);
        assert!(qty > 0);
        let budget = 10_000_000.0 * default_config().market.clothes_share;
        assert!((income / budget - 1.0).abs() < 0.01, "взял на {income}, бюджет {budget}");
    }
}
