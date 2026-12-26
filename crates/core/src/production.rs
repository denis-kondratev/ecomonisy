//! Выпуск ремесленников и износ инструментов (раздел 5 описания).

use crate::goods::{to_qty, to_units};
use crate::math::pow;
use crate::{Good, SimError, World};

impl World {
    /// Каждый бот работает по своей профессии. Товар поступает на продажу.
    pub(crate) fn produce(&mut self) -> Result<(), SimError> {
        for bot in 0..self.bots.len() {
            let labor = self.labor(bot);
            self.bots.labor[bot] = labor;
            self.bots.income_today[bot] = -self.wear_cost(bot, labor);
            (self.bots.made_today[bot], self.bots.taken_today[bot]) = (0, 0);
            if labor == 0.0 {
                continue;
            }
            let output =
                self.full_output(bot) * self.health(bot) * pow(labor, self.config.production.labor_exponent);
            let profession = self.bots.profession[bot];
            let done =
                if profession == Good::Phones { self.phone_progress(bot, output) } else { to_qty(output) };
            // Считаем до износа: после него на починку последней машины может уже не хватить.
            let repair = to_qty(self.daily_repair(bot) * labor);
            self.goods.produce(profession, bot, done)?;
            self.bots.made_today[bot] = done;
            if self.config.switches.tool_wear && !self.bots.profession[bot].is_service() {
                let tools = self.goods.own(Good::Tools, bot);
                // Округляем вверх, иначе остатки инструментов служили бы вечно.
                let worn = (tools as f64 * self.config.production.tool_wear * labor).ceil() as i64;
                // У огромных чисел `f64` теряет младшие знаки, износ не должен превысить запас.
                let worn = worn.saturating_add(repair).min(tools);
                self.goods.wear(Good::Tools, bot, worn)?;
            }
        }
        Ok(())
    }

    /// Выпуск сытого бота за полный рабочий день, в единицах товара. У артиста – мест в зале.
    pub(crate) fn full_output(&self, bot: usize) -> f64 {
        self.output_in(self.bots.profession[bot], bot)
    }

    /// То же в любой профессии, с нынешними инструментами бота.
    pub(crate) fn output_in(&self, profession: Good, bot: usize) -> f64 {
        let production = &self.config.production;
        let base = self.config.goods.get(profession).output * self.strength(profession, bot);
        if profession.is_service() {
            // Инструменты не помогут обслужить больше людей за день, а зал не бывает больше мира.
            return if self.config.switches.reach { base.min(self.bots.len() as f64) } else { base };
        }
        let capital = production.bare_hands + to_units(self.goods.own(Good::Tools, bot));
        base * pow(capital, production.capital_exponent)
    }

    /// Доля рабочего дня: чем полнее склад, тем она меньше. Ученик не производит ничего.
    fn labor(&self, bot: usize) -> f64 {
        if self.is_training(bot) {
            return 0.0;
        }
        let profession = self.bots.profession[bot];
        let stock = self.goods.shop(profession, bot);
        let usual_stock = self.config.production.max_stock_days * self.full_output(bot);
        let (stock, max_stock) = match profession {
            // Недоделанный телефон – не запас, иначе мастер бросал бы работу на середине.
            Good::Phones => {
                let workshop = self.config.phones.workshop_stock;
                // Кто с опытом и машинами делает телефон за день-два, тому двух штук на полке мало.
                let max_stock =
                    if self.boost(profession, bot) > 1.0 { workshop.max(usual_stock) } else { workshop };
                (to_units(self.whole_lots(profession, stock)), max_stock)
            }
            _ => (to_units(stock), usual_stock),
        };
        (1.0 - stock / max_stock).clamp(0.0, 1.0)
    }

    /// Голодный бот работает хуже: от `hungry_productivity` до 1.
    pub(crate) fn health(&self, bot: usize) -> f64 {
        let worst = self.config.production.hungry_productivity;
        worst + (1.0 - worst) * self.satiety(bot)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::{Goods, UNIT, basics};
    use crate::needs::Need;

    /// Мир, где у всех одинаковый запас инструментов.
    fn world_with_tools(units: i64) -> World {
        let mut world = World::new(default_config()).unwrap();
        world.goods = Goods::new(world.bots.len(), basics(0, 0, units * UNIT));
        world
    }

    fn output_of(world: &World, bot: usize) -> i64 {
        world.goods.shop(world.bots.profession[bot], bot)
    }

    #[test]
    fn bare_hands_still_produce_and_tools_help() {
        let (mut bare, mut equipped) = (world_with_tools(0), world_with_tools(2));
        bare.produce().unwrap();
        equipped.produce().unwrap();
        for bot in 0..bare.bots.len() {
            assert!(output_of(&bare, bot) > 0);
            assert!(output_of(&equipped, bot) > output_of(&bare, bot));
        }
    }

    #[test]
    fn hunger_lowers_output() {
        let (mut fed, mut hungry) = (world_with_tools(1), world_with_tools(1));
        fed.bots.satisfaction[Need::Food as usize].fill(1.0);
        hungry.bots.satisfaction[Need::Food as usize].fill(0.0);
        fed.produce().unwrap();
        hungry.produce().unwrap();
        let expected = fed.config.production.hungry_productivity;
        let total = |world: &World| world.goods.flows(Good::Food).produced as f64;
        let ratio = total(&hungry) / total(&fed);
        assert!((ratio - expected).abs() < 0.01, "{ratio}");
    }

    #[test]
    fn full_stock_stops_work() {
        let mut world = world_with_tools(1);
        let mut previous = f64::INFINITY;
        for _ in 0..400 {
            world.produce().unwrap();
            assert!(world.bots.labor[0] <= previous, "труд должен падать по мере заполнения склада");
            previous = world.bots.labor[0];
        }
        assert!(previous < 0.05, "склад почти полон, а труд {previous}");

        let profession = world.bots.profession[0];
        world.goods.produce(profession, 0, 1000 * UNIT).unwrap();
        let before = output_of(&world, 0);
        world.produce().unwrap();
        assert_eq!(output_of(&world, 0), before);
    }

    /// Износ – расход: без вычета дорогие инструменты казались бы бесплатными.
    #[test]
    fn tool_wear_is_deducted_from_income() {
        let mut world = world_with_tools(10);
        world.bots.income_today.fill(777.0);
        world.produce().unwrap();
        let worn = to_units(10 * UNIT - world.goods.own(Good::Tools, 0));
        let cost = worn * world.market_price[Good::Tools as usize];
        assert!(cost > 0.0 && (world.bots.income_today[0] + cost).abs() < 1e-6, "износ {cost}");

        world.config.switches.tool_wear = false;
        world.produce().unwrap();
        assert_eq!(world.bots.income_today[0], 0.0);
    }

    #[test]
    fn only_work_wears_tools_and_wear_can_be_switched_off() {
        let mut world = world_with_tools(1);
        let profession = world.bots.profession[0];
        world.goods.produce(profession, 0, 1000 * UNIT).unwrap();
        world.produce().unwrap();
        assert_eq!(world.goods.own(Good::Tools, 0), UNIT, "бот не работал");
        assert!(world.goods.own(Good::Tools, 1) < UNIT);

        let mut world = world_with_tools(1);
        world.config.switches.tool_wear = false;
        world.produce().unwrap();
        assert_eq!(world.goods.own(Good::Tools, 1), UNIT);
    }

    /// Артисту инструменты не помогают и не изнашиваются, а талант и сытость важны, как и всем.
    #[test]
    fn artist_sells_time_not_tools() {
        let mut world = world_with_tools(10);
        world.bots.profession.fill(Good::Shows);
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.talent[Good::Shows as usize][..2].copy_from_slice(&[1.0, 0.5]);
        world.produce().unwrap();
        assert_eq!([output_of(&world, 0), output_of(&world, 1)], [20 * UNIT, 10 * UNIT]);
        assert_eq!(world.goods.own(Good::Tools, 0), 10 * UNIT);
        assert_eq!(world.bots.income_today[0], 0.0);
    }
}
