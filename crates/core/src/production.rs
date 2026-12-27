//! Выпуск ремесленников и износ инструментов (раздел 5 описания).

use crate::goods::{Qty, to_qty, to_units};
use crate::math::pow;
use crate::{Good, SimError, World};

impl World {
    /// Каждый бот работает по своей профессии. Товар поступает на продажу.
    pub(crate) fn produce(&mut self) -> Result<(), SimError> {
        if self.config.switches.firms {
            self.start_workers_day();
        }
        for bot in 0..self.bots.len() {
            if self.has_firm(bot) {
                self.work_in_firm(bot)?;
                continue;
            }
            if self.employer(bot).is_some() {
                continue;
            }
            let day = self.time_after_road(bot);
            if self.is_jobless(bot) {
                continue;
            }
            if self.is_trader(bot) {
                self.start_trading_day(bot)?;
                continue;
            }
            let full_output = self.full_output(bot);
            let labor = self.labor(bot, full_output) * day;
            self.bots.labor[bot] = labor;
            let worked = if self.bots.profession[bot].is_hired() { 0.0 } else { labor };
            self.bots.income_today[bot] = -self.wear_cost(bot, worked);
            (self.bots.made_today[bot], self.bots.taken_today[bot]) = (0, 0);
            if labor == 0.0 {
                continue;
            }
            let output = full_output * self.health(bot) * self.labor_factor(bot, labor);
            let profession = self.bots.profession[bot];
            let output = if profession == Good::Shows { self.rehearse(bot, output) } else { output };
            let done =
                if profession == Good::Phones { self.phone_progress(bot, output) } else { to_qty(output) };
            self.stock_up(profession, bot, done)?;
            self.bots.made_today[bot] = done;
            // Наймут ли сегодня строителя или врача, утром ещё не известно.
            if !profession.is_hired() {
                self.wear_tools(bot, labor)?;
            }
        }
        Ok(())
    }

    /// Торговец ничего не делает сам. Он занят, пока едет или продаёт, а повозка портится в дороге.
    fn start_trading_day(&mut self, bot: usize) -> Result<(), SimError> {
        let (busy, rides) = self.trading_day(bot);
        self.bots.labor[bot] = busy;
        let written_off = std::mem::take(&mut self.bots.cart[bot].written_off);
        self.bots.income_today[bot] = -self.wear_cost(bot, rides) - written_off;
        (self.bots.made_today[bot], self.bots.taken_today[bot]) = (0, 0);
        if rides > 0.0 {
            self.wear_tools(bot, rides)?;
        }
        Ok(())
    }

    /// Инструменты изнашиваются от работы, а машины чинят из них же.
    pub(crate) fn wear_tools(&mut self, bot: usize, labor: f64) -> Result<(), SimError> {
        if self.config.switches.tool_wear && self.bots.profession[bot].uses_tools() {
            // Считаем до износа: после него на починку последней машины может уже не хватить.
            let repair = to_qty(self.daily_repair(bot) * labor);
            let tools = self.goods.own(Good::Tools, bot);
            // Округляем вверх, иначе остатки инструментов служили бы вечно.
            let worn = (tools as f64 * self.config.production.tool_wear * labor).ceil() as i64;
            // У огромных чисел `f64` теряет младшие знаки, износ не должен превысить запас.
            let worn = worn.saturating_add(repair).min(tools);
            self.goods.wear(Good::Tools, bot, worn)?;
        }
        Ok(())
    }

    /// Вечером видно, какую часть дня работал тот, кого нанимают. Без заказов он не изнашивает инструменты
    /// и не учится.
    pub(crate) fn finish_hired_work(&mut self) -> Result<(), SimError> {
        for bot in 0..self.bots.len() {
            if !self.bots.profession[bot].is_hired() || self.bots.made_today[bot] == 0 {
                continue;
            }
            if self.has_firm(bot) {
                self.finish_hired_firm(
                    bot,
                    self.bots.taken_today[bot] as f64 / self.bots.made_today[bot] as f64,
                )?;
                continue;
            }
            // Утром могла пропасть часть дня: вчера бот ездил за покупками.
            let morning = self.bots.labor[bot];
            let labor = morning * (self.bots.taken_today[bot] as f64 / self.bots.made_today[bot] as f64);
            self.bots.labor[bot] = labor;
            self.bots.income_today[bot] -= self.wear_cost(bot, labor);
            self.wear_tools(bot, labor)?;
        }
        Ok(())
    }

    /// Насколько бот загружен. Время не копится на складе, поэтому у того, кого нанимают, о загрузке говорят
    /// только заказы.
    pub(crate) fn workload(&self, bot: usize) -> f64 {
        if self.bots.profession[bot].is_hired() {
            let owner = self.master_of(bot);
            let capacity = self.bots.capacity[owner];
            return if capacity > 0.0 { (self.bots.sales[owner] / capacity).min(1.0) } else { 0.0 };
        }
        if self.bots.profession[bot] == Good::Trade {
            return f64::from(u8::from(self.bots.cart[bot].was_full));
        }
        self.bots.labor[bot]
    }

    /// Кладёт сделанное на полку. Цена идёт за качеством: если вещь лучше, на неё ушло больше труда.
    pub(crate) fn stock_up(&mut self, good: Good, bot: usize, done: Qty) -> Result<(), SimError> {
        if done == 0 || !self.is_judged_by_quality(good) {
            return Ok(self.goods.produce(good, bot, done)?);
        }
        let before = self.goods.shop_quality(good, bot);
        self.goods.produce_quality(good, bot, done, self.bots.quality[bot])?;
        self.bots.price[good as usize][bot] *= self.goods.shop_quality(good, bot) / before;
        Ok(())
    }

    /// Артист копит работу до дня выступления. Возвращает места на сегодня.
    fn rehearse(&mut self, bot: usize, output: f64) -> f64 {
        let (ready, days) = (self.bots.rehearsed[bot], self.bots.rehearsal_days[bot] + 1);
        if days < self.bots.show_every[bot] {
            (self.bots.rehearsed[bot], self.bots.rehearsal_days[bot]) = (ready + output, days);
            return 0.0;
        }
        (self.bots.rehearsed[bot], self.bots.rehearsal_days[bot]) = (0.0, 0);
        if days == 1 { output } else { (ready + output).min(self.largest_audience(bot)) }
    }

    /// Больше зрителей артисту не собрать: об остальных он не известен.
    fn largest_audience(&self, artist: usize) -> f64 {
        let everyone = self.bots.len() as f64;
        match (self.config.switches.reach, self.config.switches.concerts) {
            (false, _) => f64::INFINITY,
            (true, false) => everyone,
            (true, true) => self.bots.reach[artist].min(everyone),
        }
    }

    /// Мест на одном выступлении.
    pub(crate) fn hall(&self, artist: usize) -> f64 {
        self.full_output(artist) * f64::from(self.bots.show_every[artist])
    }

    /// Сколько дней до следующего выступления, 0 – оно сегодня. Считается после работы.
    pub(crate) fn days_to_show(&self, artist: usize) -> u32 {
        match self.bots.rehearsal_days[artist] {
            0 => 0,
            days => self.bots.show_every[artist].saturating_sub(days),
        }
    }

    /// Сколько стоила бы сегодня вещь того качества, которое бот делает сейчас: на полке может лежать другое.
    pub(crate) fn making_price(&self, bot: usize) -> f64 {
        let (good, bot) = (self.bots.profession[bot], self.master_of(bot));
        self.price(good, bot) * self.bots.quality[bot] / self.goods.shop_quality(good, bot)
    }

    /// Выпуск сытого бота за полный рабочий день, в единицах товара. У артиста – мест в зале, а если он
    /// выступает не каждый день, то в среднем за день. Вещь вдвое лучше делают вдвое дольше.
    pub(crate) fn full_output(&self, bot: usize) -> f64 {
        let profession = self.bots.profession[bot];
        let output = self.output_in(profession, bot) / self.bots.quality[self.master_of(bot)];
        if profession != Good::Shows {
            return output;
        }
        let days = f64::from(self.bots.show_every[bot]);
        (output * days).min(self.largest_audience(bot)) / days
    }

    /// То же в любой профессии, с нынешними инструментами бота.
    pub(crate) fn output_in(&self, profession: Good, bot: usize) -> f64 {
        let base = self.config.goods.get(profession).output * self.strength(profession, bot);
        if !profession.uses_tools() {
            // Инструменты не помогут обслужить больше людей за день, а зал не бывает больше мира.
            // С концертами работу сверх зала можно вложить в качество, поэтому её предел – в `full_output`.
            let limited = self.config.switches.reach && !self.config.switches.concerts;
            return if limited { base.min(self.bots.len() as f64) } else { base };
        }
        base * self.capital_factor(bot)
    }

    /// Во сколько раз инструменты увеличивают выпуск. За день об этом спрашивают много раз, а степень считать
    /// долго, поэтому последний ответ запоминается вместе с числом инструментов.
    pub(crate) fn capital_factor(&self, bot: usize) -> f64 {
        let production = &self.config.production;
        let tools = self.goods.own(Good::Tools, bot);
        let count = || pow(production.bare_hands + to_units(tools), production.capital_exponent);
        let Some(known) = self.known_capital.get(bot) else {
            return count();
        };
        let (known_tools, factor) = known.get();
        if known_tools == tools {
            return factor;
        }
        let factor = match self.capital_table.get(tools as usize) {
            Some(cell) if cell.get().is_nan() => {
                cell.set(count());
                cell.get()
            }
            Some(cell) => cell.get(),
            None => count(),
        };
        known.set((tools, factor));
        factor
    }

    /// Какая часть дневного выпуска получится за такую часть дня.
    pub(crate) fn labor_factor(&self, bot: usize, labor: f64) -> f64 {
        // Полный день – самый частый случай, а степень считать долго.
        if labor == 1.0 {
            return 1.0;
        }
        let count = || pow(labor, self.config.production.labor_exponent);
        let Some(known) = self.known_labor.get(bot) else {
            return count();
        };
        let (known_labor, factor) = known.get();
        if known_labor == labor {
            return factor;
        }
        let factor = count();
        known.set((labor, factor));
        factor
    }

    /// Доля рабочего дня: чем полнее склад, тем она меньше. Ученик не производит ничего.
    pub(crate) fn labor(&self, bot: usize, full_output: f64) -> f64 {
        if self.is_training(bot) {
            return 0.0;
        }
        let profession = self.bots.profession[bot];
        let stock = self.goods.shop(profession, bot);
        let usual_stock = self.config.production.max_stock_days * full_output;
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

    /// Голодный бот работает хуже: от `hungry_productivity` до 1. Больной – тоже.
    pub(crate) fn health(&self, bot: usize) -> f64 {
        let worst = self.config.production.hungry_productivity;
        (worst + (1.0 - worst) * self.satiety(bot)) * self.fitness(bot)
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

    /// Вещь вчетверо лучше делают вчетверо дольше и просят за неё вчетверо больше.
    #[test]
    fn better_things_take_more_work_and_cost_more() {
        let made = |quality: f64, days: u32| {
            let mut world = world_with_tools(8);
            world.bots.profession.fill(Good::Clothes);
            world.bots.quality.fill(quality);
            for _ in 0..days {
                world.produce().unwrap();
            }
            (output_of(&world, 0) as f64, world.price(Good::Clothes, 0), world)
        };
        let ((simple, price, _), (fine, fine_price, _)) = (made(1.0, 1), made(4.0, 1));
        assert!((simple / fine - 4.0).abs() < 0.05, "{simple} {fine}");
        assert!((fine_price / price - 4.0).abs() < 1e-9);

        // Мастер поднял качество, а на полке ещё старое: цена идёт за средним качеством полки.
        let (_, _, mut world) = made(1.0, 5);
        world.bots.quality.fill(2.0);
        world.produce().unwrap();
        let shelf = world.goods.shop_quality(Good::Clothes, 0);
        assert!(shelf > 1.0 && shelf < 1.5);
        assert!((world.price(Good::Clothes, 0) / price - shelf).abs() < 1e-9);
        assert!((world.making_price(0) / price - 2.0).abs() < 1e-9);
    }

    /// Артист с охватом 100 и талантом 1 выступает раз в `every` дней.
    fn artist(every: u32, quality: f64) -> World {
        let mut world = world_with_tools(0);
        world.bots.profession.fill(Good::Food);
        world.bots.profession[0] = Good::Shows;
        world.bots.talent[Good::Shows as usize][0] = 1.0;
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.reach[0] = 100.0;
        (world.bots.show_every[0], world.bots.quality[0]) = (every, quality);
        world
    }

    #[test]
    fn concert_gathers_several_days_of_work() {
        let seats = |every: u32, quality: f64| {
            let mut world = artist(every, quality);
            (0..6)
                .map(|_| {
                    world.goods.start_day();
                    world.produce().unwrap();
                    let seats = output_of(&world, 0) / UNIT;
                    assert_eq!(world.days_to_show(0) == 0, seats > 0);
                    world.close_services().unwrap();
                    seats
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(seats(1, 5.0), [20; 6]);
        assert_eq!(seats(3, 5.0), [0, 0, 60, 0, 0, 60]);
        assert_eq!(seats(3, 1.0), [0, 0, 100, 0, 0, 100], "больше охвата не собрать");
        assert_eq!((artist(3, 5.0).hall(0), artist(3, 1.0).hall(0)), (60.0, 100.0));
    }

    /// Один артист на весь мир, все хотят веселиться раз в неделю и могут платить: зал дорастает до всех ботов.
    #[test]
    fn concert_hall_grows_to_the_whole_world_when_demand_allows() {
        let mut world = artist(7, 1.0);
        world.day = 1;
        world.config.switches.quality = false;
        world.config.switches.career_change = false;
        world.bots.reach[0] = world.config.reach.start;
        world.bots.price[Good::Shows as usize].fill(10.0);
        let (mut largest, mut hall) = (0, 0.0_f64);
        for _ in 0..700 {
            world.day += 1;
            world.goods.start_day();
            world.produce().unwrap();
            world.trade().unwrap();
            let sold = world.purchases.iter().filter(|purchase| purchase.good == Good::Shows).count();
            largest = largest.max(sold);
            for bot in 1..world.bots.len() {
                let joy = &mut world.bots.satisfaction[Need::Pleasure as usize][bot];
                *joy = (*joy - 0.1).max(0.0);
                if world.goods.own(Good::Shows, bot) > 0 {
                    *joy += 0.7;
                }
                let tickets = world.goods.own(Good::Shows, bot);
                world.goods.consume(Good::Shows, bot, tickets).unwrap();
            }
            world.close_services().unwrap();
            world.spread_fame();
            hall = hall.max(world.hall(0));
        }
        // Сам артист в зале не сидит, поэтому последнее место всегда пустует и зал то дорастает до мира, то нет.
        assert_eq!(hall, 1000.0);
        assert!(largest >= 950, "{largest}");
    }
}
