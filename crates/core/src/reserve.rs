//! Запас денег и бережливость (раздел 4 описания, «Запас»).

use crate::needs::Need;
use crate::{DAYS_PER_MONTH, Good, World};

/// Без чего не прожить: на это и нужен запас.
const ESSENTIAL: [Good; 4] = [Good::Food, Good::Clothes, Good::Housing, Good::Medicine];

impl World {
    /// За сколько дней бот судит о своих обычных тратах: за столько же, на сколько копит.
    fn reserve_days(&self) -> f64 {
        self.config.reserve.months * f64::from(DAYS_PER_MONTH)
    }

    /// Вечер: сколько бот тратит на необходимое в среднем за день. Своё, взятое себе, тоже трата, по рыночной цене:
    /// если дело остановится, это придётся покупать.
    pub(crate) fn note_essential_spending(&mut self) {
        let days = f64::from(self.day).min(self.reserve_days()).max(1.0);
        let mut today = vec![0.0; self.bots.len()];
        for purchase in self.purchases.iter().chain(&self.own_uses) {
            if ESSENTIAL.contains(&purchase.good) {
                today[purchase.buyer] += purchase.cost as f64;
            }
        }
        for (usual, today) in self.bots.essential_spending.iter_mut().zip(today) {
            *usual += (today - *usual) / days;
        }
    }

    /// Насколько закрыт запас, от 0 до 1.
    pub(crate) fn reserve_closed(&self, bot: usize) -> f64 {
        let enough = self.bots.essential_spending[bot] * self.reserve_days();
        let money = self.money(bot) as f64;
        if money >= enough { 1.0 } else { money / enough }
    }

    /// Утро: насколько боту сегодня хочется каждой из потребностей. Бережливый, пока не накопил запас,
    /// сдерживает всё, без чего можно прожить, а выше личного потолка не хочет ничего и богатый.
    pub(crate) fn review_desires(&mut self) {
        self.review_levels();
        self.set_desires(self.config.switches.reserve, self.config.switches.ceiling);
    }

    /// Записывает желания. `reserve` и `ceiling` – сдерживают ли их бережливость и личный потолок.
    pub(crate) fn set_desires(&mut self, reserve: bool, ceiling: bool) {
        let restraint = |bot| 1.0 - self.bots.frugality[bot] * (1.0 - self.reserve_closed(bot));
        let restraints: Vec<f64> =
            (0..self.bots.len()).map(|bot| if reserve { restraint(bot) } else { 1.0 }).collect();
        for need in Need::ALL {
            let mut desire = std::mem::take(&mut self.bots.desire[need as usize]);
            for (bot, desire) in desire.iter_mut().enumerate() {
                let held = if need.is_above_reserve() { restraints[bot] } else { 1.0 };
                *desire = held * if ceiling { self.within_ceiling(need, bot) } else { 1.0 };
            }
            self.bots.desire[need as usize] = desire;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goals::correlation;
    use crate::goods::{Goods, UNIT, basics};
    use crate::rng::Purpose;

    /// Два одинаковых бота отличаются только бережливостью, продавец предлагает билеты.
    fn twins(frugality: [f64; 2], months_saved: f64) -> World {
        let mut config = default_config();
        config.population = 3;
        (config.initial_money.mean, config.initial_money.deviation) = (1_000_000, 0);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(3, basics(3 * UNIT, 100 * UNIT, 0));
        world.bots.profession = vec![Good::Food, Good::Food, Good::Shows];
        for satisfaction in &mut world.bots.satisfaction {
            satisfaction.fill(1.0);
        }
        world.bots.satisfaction[Need::Pleasure as usize].fill(0.0);
        world.bots.ceiling.fill(12.0);
        world.bots.review_day.fill(29);
        world.bots.frugality[..2].copy_from_slice(&frugality);
        // Денег хватает на столько месяцев обычной жизни.
        world.bots.essential_spending.fill(1_000_000.0 / (30.0 * months_saved));
        world.goods.produce(Good::Shows, 2, 100 * UNIT).unwrap();
        world
    }

    /// Сколько каждый из двоих потратил. Билет стоит `price`.
    fn spent(mut world: World, price: f64) -> [i64; 2] {
        world.bots.price[Good::Shows as usize].fill(price);
        world.market_price[Good::Shows as usize] = price;
        world.review_desires();
        let mut fair = world.open_fair();
        [0, 1].map(|bot| {
            let mut rng = world.rng(bot, Purpose::Offers);
            world.go_shopping(bot, &mut fair, &mut rng).unwrap();
            1_000_000 - world.money(bot)
        })
    }

    /// Пока запаса нет, бережливый не ходит на выступления, на которые транжира идёт. Когда запас есть, оба живут
    /// одинаково.
    #[test]
    fn frugal_twin_saves_first() {
        // Без ограничений билет стоил бы для бота одного процента денег, то есть 10 000.
        assert_eq!(spent(twins([0.0, 1.0], 3.0), 7000.0), [7000, 0]);
        assert_eq!(spent(twins([0.0, 1.0], 6.0), 7000.0), [7000, 7000]);
        let mut careless = twins([0.0, 1.0], 3.0);
        careless.config.switches.reserve = false;
        assert_eq!(spent(careless, 7000.0), [7000, 7000]);
    }

    /// Запас сдерживает только то, что выше него самого.
    #[test]
    fn reserve_restrains_only_what_is_above_it() {
        let mut world = twins([0.5, 1.0], 3.0);
        world.review_desires();
        let desires = |bot: usize| Need::ALL.map(|need| world.bots.desire[need as usize][bot]);
        assert_eq!(desires(0), [1.0, 1.0, 1.0, 1.0, 0.75, 0.75, 0.75, 0.75, 0.75]);
        assert_eq!(desires(1)[Need::Status as usize], 0.5);
    }

    /// Запас меряется в месяцах трат на необходимое: развлечения в них не входят.
    #[test]
    fn reserve_counts_only_essential_spending() {
        let mut world = twins([0.5, 0.5], 1.0);
        world.bots.essential_spending.fill(0.0);
        for day in 1..=400 {
            world.day = day;
            world.own_uses.clear();
            world.note_own_use(Good::Food, 0, UNIT, 250.0);
            world.note_own_use(Good::Shows, 1, UNIT, 10_000.0);
            world.note_essential_spending();
        }
        assert!((world.bots.essential_spending[0] - 250.0).abs() < 1e-9);
        assert_eq!(world.bots.essential_spending[1], 0.0);
        assert_eq!(world.reserve_closed(1), 1.0);
        world.bots.essential_spending[0] = 1_000_000.0 / 90.0;
        assert!((world.reserve_closed(0) - 0.5).abs() < 1e-9, "денег на три месяца из шести");
    }

    #[test]
    fn frugality_is_bell_shaped_and_independent() {
        let world = World::new(default_config()).unwrap();
        let frugality = &world.bots.frugality;
        let mean = frugality.iter().sum::<f64>() / frugality.len() as f64;
        assert!((mean - 0.5).abs() < 0.03, "{mean}");
        assert!(frugality.iter().all(|value| (0.0..=1.0).contains(value)));
        for other in [&world.bots.ambition, &world.bots.resolve, &world.bots.envy] {
            assert!(correlation(frugality, other).abs() < 0.1);
        }
    }
}
