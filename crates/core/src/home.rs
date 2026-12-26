//! Дом и мебель (раздел 4 описания, «Дом» и «Мебель»).

use crate::choice::Shopper;
use crate::goods::{Qty, to_units};
use crate::needs::{Effects, Need};
use crate::{DAYS_PER_YEAR, Good, SimError, World};

impl World {
    /// Размер дома – сколько работы строителя в него вложено и ещё не износилось.
    pub(crate) fn home_size(&self, bot: usize) -> f64 {
        to_units(self.goods.own(Good::Housing, bot))
    }

    /// Мест для мебели тем больше, чем больше дом.
    pub(crate) fn furniture_places(&self, bot: usize) -> f64 {
        self.config.furniture.places * self.home_size(bot) / self.config.housing.usual_size
    }

    /// Польза работы в доме, предмета мебели или дня врача, в тех же мерках, что у одежды. Во сколько бот их ценит,
    /// правила говорят прямо, поэтому мерка одна: сколько пользы приносит простая вещь в пустой гардероб на каждую
    /// долю денег, которую бот за неё отдаст.
    pub(crate) fn money_benefit(&self, good: Good, bot: usize, quality: f64) -> f64 {
        let consumption = &self.config.consumption;
        let share_of_money =
            self.worth(good, &Shopper::plain(bot), quality) / (self.money(bot) as f64).max(1.0);
        let clothes = self.config.needs.clothes.effect / (consumption.wardrobe * consumption.clothes_wear);
        share_of_money * clothes / self.config.quality.clothes_worth
    }

    /// Вечер дома: мебель даёт удобство, а дом и мебель понемногу изнашиваются. Дом закрывает потребность
    /// в жилье настолько, насколько он велик.
    pub(crate) fn live_at_home(&mut self, bot: usize, gains: &mut Effects) -> Result<(), SimError> {
        if self.is_available(Good::Furniture) {
            let config = &self.config.furniture;
            let (places, daily_wear) = (config.places, 1.0 / config.lifetime);
            let own = self.goods.own(Good::Furniture, bot);
            self.enjoy(bot, gains, Good::Furniture, (to_units(own) / places).min(1.0));
            let worn = worn_today(&mut self.bots.furniture_rest[bot], own, daily_wear);
            self.goods.wear(Good::Furniture, bot, worn)?;
        }
        if self.is_available(Good::Housing) {
            let config = &self.config.housing;
            let (usual, daily_wear) = (config.usual_size, config.yearly_wear / f64::from(DAYS_PER_YEAR));
            let own = self.goods.own(Good::Housing, bot);
            let worn = worn_today(&mut self.bots.home_rest[bot], own, daily_wear);
            self.goods.wear(Good::Housing, bot, worn)?;
            self.bots.satisfaction[Need::Housing as usize][bot] = (self.home_size(bot) / usual).min(1.0);
        }
        Ok(())
    }
}

/// Дом и мебель служат годами, и за день изнашиваются тысячные доли. Остаток от округления переносим на завтра,
/// иначе маленькое изнашивалось бы намного быстрее большого.
fn worn_today(rest: &mut f64, own: Qty, share: f64) -> Qty {
    let exact = own as f64 * share + *rest;
    let worn = (exact as Qty).min(own);
    *rest = exact - worn as f64;
    worn
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::{Goods, UNIT, basics, to_qty};
    use crate::rng::Purpose;
    use crate::{Money, WorldConfig};

    const BUYER: usize = 0;
    const MASTER: usize = 1;
    const PRICE: f64 = 1000.0;

    /// Сытый покупатель с домом такого размера и мастер, у которого вдоволь своего товара по 1000.
    fn yard(master: Good, money: Money, home: i64) -> World {
        let mut config: WorldConfig = default_config();
        config.population = 2;
        (config.initial_money.mean, config.initial_money.deviation) = (money, 0);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(2, basics(3 * UNIT, 100 * UNIT, 0));
        world.bots.profession = vec![Good::Food, master];
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.review_day.fill(5);
        give(&mut world, Good::Housing, home * UNIT);
        world.goods.produce(master, MASTER, 1_000_000 * UNIT).unwrap();
        world.bots.price[master as usize][MASTER] = PRICE;
        world.market_price[master as usize] = PRICE;
        world
    }

    fn give(world: &mut World, good: Good, qty: Qty) {
        world.goods.produce(good, BUYER, qty).unwrap();
        world.goods.hand_over(good, BUYER, BUYER, qty).unwrap();
    }

    /// Покупатель идёт на рынок. Возвращает, сколько он купил.
    fn visit(world: &mut World, good: Good) -> Qty {
        let before = world.goods.own(good, BUYER);
        let mut fair = world.open_fair();
        let mut rng = world.rng(BUYER, Purpose::Offers);
        world.go_shopping(BUYER, &mut fair, &mut rng).unwrap();
        world.goods.verify().unwrap();
        world.ledger.verify().unwrap();
        world.goods.own(good, BUYER) - before
    }

    /// Простой мир с расчётным ответом: доход равен тратам, цена не меняется. Дом приходит к размеру, при котором
    /// ещё одна единица стоит ровно свою цену, `worth * деньги / цена`, и с какого бы размера ни начал.
    #[test]
    fn house_comes_to_the_calculated_size() {
        let money = 10_000_000;
        for start in [100, 5000] {
            let mut world = yard(Good::Housing, money, start);
            let worth = world.config.housing.worth;
            let expected = worth * money as f64 / PRICE;
            let mut spent = 0;
            for day in 0..20 * DAYS_PER_YEAR {
                visit(&mut world, Good::Housing);
                let cost = money - world.money(BUYER);
                world.ledger.transfer(world.bots.accounts[MASTER], world.bots.accounts[BUYER], cost).unwrap();
                world.live_at_home(BUYER, &mut Effects::default()).unwrap();
                if day >= 19 * DAYS_PER_YEAR {
                    spent += cost;
                }
            }
            let size = world.home_size(BUYER);
            // Сразу после покупки дом равен расчётному, к вечеру изнашивается на 0,014%.
            assert!((size / expected - 1.0).abs() < 1e-3, "из {start}: {size} вместо {expected}");
            // Ремонт обходится в `worth * износ` от денег в год, сколько бы их ни было.
            let repair = spent as f64 / money as f64;
            let expected = worth * world.config.housing.yearly_wear;
            assert!((repair / expected - 1.0).abs() < 0.01, "{repair} вместо {expected}");
        }
    }

    #[test]
    fn hungry_bot_does_not_build() {
        let bought = |food: f64| {
            let mut world = yard(Good::Housing, 10_000_000, 360);
            world.bots.satisfaction[Need::Food as usize][BUYER] = food;
            visit(&mut world, Good::Housing)
        };
        assert!(bought(1.0) > 0);
        assert_eq!(bought(0.1), 0);
    }

    /// Дом из одной единицы теряет за день 0,14 тысячной. Без переноса остатка он не изнашивался бы вовсе.
    #[test]
    fn small_and_big_houses_wear_at_the_same_rate() {
        for size in [1, 360, 10_000] {
            let mut world = yard(Good::Housing, 0, size);
            for _ in 0..DAYS_PER_YEAR {
                world.live_at_home(BUYER, &mut Effects::default()).unwrap();
            }
            world.goods.verify().unwrap();
            let left = world.home_size(BUYER) / size as f64;
            assert!((left - 0.951).abs() < 0.002, "{size}: {left}");
            assert_eq!(
                world.goods.flows(Good::Housing).worn,
                size * UNIT - world.goods.own(Good::Housing, BUYER)
            );
        }
    }

    /// Потребность в жилье закрыта полностью в обычном доме и больше, частично – в меньшем.
    #[test]
    fn housing_need_is_closed_by_a_usual_house() {
        let closed = |size: i64| {
            let mut world = yard(Good::Housing, 0, size);
            world.live_at_home(BUYER, &mut Effects::default()).unwrap();
            world.bots.satisfaction[Need::Housing as usize][BUYER]
        };
        assert!((closed(180) - 0.5).abs() < 0.001);
        assert_eq!([closed(400), closed(4000)], [1.0, 1.0]);
    }

    /// Непроданное время пропадает, а инструменты строителя изнашиваются только за отработанную часть дня.
    #[test]
    fn builder_sells_time_and_works_only_to_order() {
        let day = |sold: f64| {
            let mut world = yard(Good::Housing, 0, 360);
            world.goods = Goods::new(2, basics(0, 0, 100 * UNIT));
            world.bots.labor.fill(1.0);
            let made = 2 * UNIT;
            world.goods.produce(Good::Housing, MASTER, made).unwrap();
            let taken = (made as f64 * sold) as Qty;
            world.goods.hand_over(Good::Housing, MASTER, BUYER, taken).unwrap();
            (world.bots.made_today[MASTER], world.bots.taken_today[MASTER]) = (made, taken);
            world.finish_hired_work().unwrap();
            world.close_services().unwrap();
            world.goods.verify().unwrap();
            let lost = world.goods.flows(Good::Housing).lost;
            (lost, world.goods.shop(Good::Housing, MASTER), world.goods.flows(Good::Tools).worn)
        };
        let (lost, stock, full_wear) = day(1.0);
        assert_eq!((lost, stock), (0, 0));
        assert!(full_wear > 0);
        assert_eq!(day(0.5), (UNIT, 0, full_wear / 2));
        assert_eq!(day(0.0), (2 * UNIT, 0, 0));
    }

    /// Мест для мебели столько, сколько позволяет дом: в доме вдвое больше их вдвое больше.
    #[test]
    fn bigger_house_holds_more_furniture() {
        let furnished = |home: i64| {
            let mut world = yard(Good::Furniture, 1_000_000_000, home);
            visit(&mut world, Good::Furniture);
            world.goods.own(Good::Furniture, BUYER)
        };
        assert_eq!([360, 720, 1080].map(furnished), [10 * UNIT, 20 * UNIT, 30 * UNIT]);
    }

    /// Сверх обычного дома следующая вещь нужна меньше: огромный дом перестают заставлять. В обычном доме правило
    /// ничего не меняет.
    #[test]
    fn furniture_beyond_a_usual_house_is_wanted_less_and_less() {
        let money = 100_000_000;
        let bought_with = |power: f64, rule: bool, home: i64| {
            let mut world = yard(Good::Furniture, money, home);
            world.config.switches.furniture_plenty = rule;
            world.config.furniture.plenty_power = power;
            world.config.market.daily_share = 1.0;
            visit(&mut world, Good::Furniture) / UNIT
        };
        let bought = |rule: bool, home: i64| bought_with(1.0, rule, home);
        assert_eq!(bought(true, 360), bought(false, 360));
        let places = 10_000.0;
        // Первая вещь в пустом доме стоит для бота 16% денег, без насыщения он занял бы почти все места.
        let empty = 0.16 * money as f64;
        assert_eq!(bought(false, 360_000), (places * (1.0 - PRICE / empty)).ceil() as i64);
        let expected = 10.0 * empty / (PRICE + empty * 10.0 / places);
        assert_eq!(bought(true, 360_000), expected.ceil() as i64);
        // Чем выше степень, тем раньше остановка: последняя купленная вещь ещё стоит своей цены, следующая – уже нет.
        for power in [2.0, 3.0] {
            let count = bought_with(power, true, 360_000) as f64;
            let worth = |n: f64| empty * (1.0 - n / places) * crate::math::pow(10.0 / n, power);
            assert!(worth(count - 1.0) > PRICE && worth(count) <= PRICE * 1.001, "{power}: {count}");
        }
        assert_eq!(bought_with(2.0, true, 360), bought(true, 360), "в обычном доме степень ничего не меняет");
    }

    /// Замена старого на лучшее в большом доме стоит меньше во столько же раз.
    #[test]
    fn renewal_beyond_a_usual_house_is_wanted_less() {
        let renewed = |rule: bool, home: i64| {
            let mut world = yard(Good::Furniture, 1_000_000, home);
            world.config.switches.furniture_plenty = rule;
            world.config.market.daily_share = 1.0;
            let places = world.furniture_places(BUYER) as i64 * UNIT;
            give(&mut world, Good::Furniture, places);
            let stock = world.goods.shop(Good::Furniture, MASTER);
            world.goods.lose(Good::Furniture, MASTER, stock).unwrap();
            world.goods.produce_quality(Good::Furniture, MASTER, 1000 * UNIT, 4.0).unwrap();
            world.bots.price[Good::Furniture as usize][MASTER] = 20_000.0;
            visit(&mut world, Good::Furniture);
            assert_eq!(world.goods.own(Good::Furniture, BUYER), places);
            world.goods.flows(Good::Furniture).discarded
        };
        assert!(renewed(true, 360) > 0);
        assert_eq!(renewed(true, 360), renewed(false, 360));
        assert!(renewed(false, 3600) > 0, "без правила простор ничего не меняет");
        assert_eq!(renewed(true, 3600), 0, "вещей вдесятеро больше обычного, менять незачем");
    }

    /// Дом обветшал: лишняя мебель остаётся, но новую, даже намного лучше, не покупают.
    #[test]
    fn crowded_house_keeps_furniture_but_takes_no_more() {
        let after = |home: i64| {
            let mut world = yard(Good::Furniture, 1_000_000_000, 0);
            world.goods = Goods::new(2, basics(3 * UNIT, 100 * UNIT, 0));
            give(&mut world, Good::Housing, home * UNIT);
            give(&mut world, Good::Furniture, 10 * UNIT);
            world.goods.produce_quality(Good::Furniture, MASTER, 100 * UNIT, 4.0).unwrap();
            visit(&mut world, Good::Furniture);
            (world.goods.own(Good::Furniture, BUYER), world.goods.own_quality(Good::Furniture, BUYER))
        };
        assert_eq!(after(180), (10 * UNIT, 1.0), "мест пять, вещей десять");
        let (count, quality) = after(360);
        assert_eq!(count, 10 * UNIT);
        assert!(quality > 2.0, "в целом доме старое меняют на лучшее: {quality}");
    }

    /// Мебель служит столько, сколько задано, и даёт удобство.
    #[test]
    fn furniture_wears_out_and_gives_comfort() {
        let mut world = yard(Good::Furniture, 0, 360);
        give(&mut world, Good::Furniture, 10 * UNIT);
        world.config.furniture.lifetime = 100.0;
        let mut gains = Effects::default();
        world.live_at_home(BUYER, &mut gains).unwrap();
        assert_eq!(world.goods.flows(Good::Furniture).worn, to_qty(0.1));
        assert!((gains[Need::Comfort as usize] - world.config.needs.comfort.effect).abs() < 1e-9);
    }
}
