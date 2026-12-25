//! Потребление, удовлетворённость и натуральное хозяйство (раздел 4 описания).

use crate::goods::{Qty, to_qty, to_units};
use crate::{Good, SimError, World};

/// Потребности, для которых в мире есть товары, снизу вверх (раздел 4 описания).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    Food,
    Clothes,
}

impl Need {
    pub const COUNT: usize = 2;
    pub const ALL: [Self; Self::COUNT] = [Self::Food, Self::Clothes];
}

/// Прирост удовлетворённости по каждой потребности. Одна вещь может закрывать несколько.
pub(crate) type Effects = [f64; Need::COUNT];

/// Товары, которые бот покупает для себя.
pub(crate) const PERSONAL: [Good; 2] = [Good::Food, Good::Clothes];

impl World {
    /// Производитель еды сначала ест своё и продаёт остальное, в том числе остатки от прошлой профессии.
    /// Ограничений нет: голодать рядом с полным складом незачем. Свои вещи он берёт уже на рынке,
    /// из общего бюджета.
    pub(crate) fn take_own_food(&mut self) -> Result<(), SimError> {
        let price = self.market_price[Good::Food as usize];
        for bot in 0..self.bots.len() {
            let wanted = self.wanted(Good::Food, bot).min(self.goods.shop(Good::Food, bot));
            let qty = self.whole_lots(Good::Food, wanted);
            self.goods.hand_over(Good::Food, bot, bot, qty)?;
            if self.bots.profession[bot] == Good::Food {
                self.bots.price_search[bot].record_own_use(qty);
            }
            // Свой товар – тоже доход, иначе фермер казался бы беднее, чем он есть.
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
        let food = self.bots.satisfaction[Need::Food as usize][bot];
        (food / self.config.needs.hunger_threshold).clamp(0.0, 1.0)
    }

    pub(crate) fn is_hungry(&self, bot: usize) -> bool {
        self.satiety(bot) < 1.0
    }

    pub(crate) fn consume(&mut self) -> Result<(), SimError> {
        let consumption = self.config.consumption.clone();
        let daily_food = to_qty(consumption.food_per_day);
        let wardrobe = to_qty(consumption.wardrobe);
        for bot in 0..self.bots.len() {
            self.forage_if_destitute(bot)?;

            let mut gains = Effects::default();
            let eaten = self.goods.own(Good::Food, bot).min(daily_food);
            self.goods.consume(Good::Food, bot, eaten)?;
            self.enjoy(&mut gains, Good::Food, eaten as f64 / daily_food as f64);

            let clothes = self.goods.own(Good::Clothes, bot);
            self.enjoy(&mut gains, Good::Clothes, (clothes as f64 / wardrobe as f64).min(1.0));
            let worn = ((clothes as f64 * consumption.clothes_wear).ceil() as Qty).min(clothes);
            self.goods.wear(Good::Clothes, bot, worn)?;
            self.satisfy(bot, &gains);
        }
        Ok(())
    }

    /// Что даёт дневная норма товара. Инструменты потребностей не закрывают.
    fn effects(&self, good: Good) -> Effects {
        let needs = &self.config.needs;
        let mut effects = Effects::default();
        match good {
            Good::Food => effects[Need::Food as usize] = needs.food.effect,
            Good::Clothes => effects[Need::Clothes as usize] = needs.clothes.effect,
            Good::Tools => {}
        }
        effects
    }

    /// Добавляет пользу от сегодняшнего потребления. `share` – доля от дневной нормы.
    fn enjoy(&self, gains: &mut Effects, good: Good, share: f64) {
        for (gain, effect) in gains.iter_mut().zip(self.effects(good)) {
            *gain += effect * share;
        }
    }

    /// Удовлетворённость убывает каждый день и растёт от всего, чем бот сегодня пользовался.
    fn satisfy(&mut self, bot: usize, gains: &Effects) {
        for need in Need::ALL {
            let decay = self.config.needs.get(need).decay;
            let value = &mut self.bots.satisfaction[need as usize][bot];
            *value = (*value - decay + gains[need as usize]).clamp(0.0, 1.0);
        }
    }

    /// Насколько полезна боту единица товара: сумма по всем потребностям, которые он закрывает.
    pub(crate) fn benefit(&self, good: Good, bot: usize) -> f64 {
        let consumption = &self.config.consumption;
        let daily_norm = match good {
            Good::Food => consumption.food_per_day,
            Good::Clothes => consumption.wardrobe * consumption.clothes_wear,
            Good::Tools => return 0.0,
        };
        let effects = self.effects(good);
        let used = Need::ALL.into_iter().filter(|&need| effects[need as usize] > 0.0);
        used.map(|need| self.priority(need, bot) * effects[need as usize] / daily_norm).sum()
    }

    /// Насколько потребность важна боту сейчас. Незакрытые нижние потребности ослабляют верхние,
    /// а сильный голод перебивает всё.
    fn priority(&self, need: Need, bot: usize) -> f64 {
        let needs = &self.config.needs;
        // Товар нужен на завтра, поэтому считаем, что сегодняшний спад уже случился.
        let after_decay =
            |need: Need| (self.bots.satisfaction[need as usize][bot] - needs.get(need).decay).clamp(0.0, 1.0);
        let priority = needs.get(need).preference * (1.0 - after_decay(need));
        if need == Need::Food {
            return priority;
        }
        let lower = &Need::ALL[..need as usize];
        let open: f64 = lower.iter().map(|&need| 1.0 - (after_decay(need) / needs.threshold).min(1.0)).sum();
        let gate = 1.0 - needs.order * open / lower.len() as f64;
        priority * gate * self.satiety(bot)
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
        world.take_own_food().unwrap();
        let config = &world.config.consumption;
        assert_eq!(world.goods.own(Good::Food, farmer), to_qty(config.food_per_day * config.food_stock_days));
        assert_eq!(world.wanted(Good::Food, farmer), 0);
        // Денег нет, но своя еда бюджетом не ограничена и считается доходом по рыночной цене.
        let eaten = to_units(world.goods.own(Good::Food, farmer));
        assert_eq!(world.bots.income_today[farmer], eaten * world.market_price[Good::Food as usize]);
    }

    /// Гардероб изнашивается на заданную долю, и до последней нитки: остаток не вечен.
    #[test]
    fn clothes_wear_out() {
        let mut world = world(0, 0);
        world.goods = Goods::new(world.bots.len(), [0, 20 * UNIT, 0]);
        world.consume().unwrap();
        let worn = to_qty(20.0 * world.config.consumption.clothes_wear);
        assert_eq!(world.goods.own(Good::Clothes, 0), 20 * UNIT - worn);
        assert_eq!(world.goods.flows(Good::Clothes).worn, worn * world.bots.len() as Qty);
        for _ in 0..3000 {
            world.consume().unwrap();
        }
        assert_eq!(world.goods.own(Good::Clothes, 0), 0);
    }

    /// Одна вещь закрывает сразу две потребности: удовлетворённость растёт по обеим.
    #[test]
    fn gains_from_several_things_add_up() {
        let mut world = world(0, 0);
        for need in Need::ALL {
            world.bots.satisfaction[need as usize][0] = 0.5;
        }
        let mut gains = Effects::default();
        world.enjoy(&mut gains, Good::Food, 0.2);
        world.enjoy(&mut gains, Good::Food, 0.4);
        world.enjoy(&mut gains, Good::Clothes, 1.0);
        world.enjoy(&mut gains, Good::Tools, 1.0);
        world.satisfy(0, &gains);
        let needs = &world.config.needs;
        let after = |need: Need, gain: f64| 0.5 - needs.get(need).decay + gain;
        let expected =
            [after(Need::Food, 0.6 * needs.food.effect), after(Need::Clothes, needs.clothes.effect)];
        for need in Need::ALL {
            assert!((world.bots.satisfaction[need as usize][0] - expected[need as usize]).abs() < 1e-12);
        }
    }
}
