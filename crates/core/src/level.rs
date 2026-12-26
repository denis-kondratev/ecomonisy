//! Личный потолок, уровень жизни и желаемый уровень (раздел 4 описания).

use crate::World;
use crate::needs::Need;

/// Всего потребностей в описании: выше потолка не бывает.
pub const TOP_LEVEL: f64 = 12.0;
/// Самому скромному нужна только еда.
pub const LOWEST_CEILING: f64 = 1.0;
/// Место запаса денег среди потребностей.
const RESERVE_NUMBER: f64 = 5.0;

/// Что держит бота на его уровне.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Всё, чего бот хочет, у него есть.
    Ceiling,
    /// Хочется большего, но пока не по карману.
    Wallet,
}

/// Насколько желание потребности с таким номером помещается под желаемым уровнем. Граница мягкая.
fn within(desired: f64, number: f64) -> f64 {
    (desired - number + 1.0).clamp(0.0, 1.0)
}

impl World {
    /// Уровень жизни – сумма закрытых потребностей, которые в этом мире есть.
    pub(crate) fn level(&self, bot: usize) -> f64 {
        self.closed_needs(bot).map(|(_, closed)| closed).sum()
    }

    /// Номер каждой потребности и насколько она закрыта.
    fn closed_needs(&self, bot: usize) -> impl Iterator<Item = (f64, f64)> {
        let threshold = self.config.needs.threshold;
        let needs = Need::ALL.into_iter().filter(|&need| self.can_be_satisfied(need));
        let closed = needs.map(move |need| {
            let closed = (self.bots.satisfaction[need as usize][bot] / threshold).min(1.0);
            (need.number(), closed)
        });
        let reserve = self.config.switches.reserve.then(|| (RESERVE_NUMBER, self.reserve_closed(bot)));
        closed.chain(reserve)
    }

    /// Утро: уровень каждого, каким он был вчера вечером, и чего бот хочет. Знакомые, которые живут лучше,
    /// поднимают желаемый уровень завистливого выше его собственного потолка, но никогда не опускают.
    pub(crate) fn review_levels(&mut self) {
        // То же, что `level`, но по потребностям: так быстрее.
        let mut levels = vec![0.0; self.bots.len()];
        let threshold = self.config.needs.threshold;
        for need in Need::ALL.into_iter().filter(|&need| self.can_be_satisfied(need)) {
            for (level, satisfaction) in levels.iter_mut().zip(&self.bots.satisfaction[need as usize]) {
                *level += (satisfaction / threshold).min(1.0);
            }
        }
        if self.config.switches.reserve {
            for (bot, level) in levels.iter_mut().enumerate() {
                *level += self.reserve_closed(bot);
            }
        }
        self.bots.level = levels;
        for bot in 0..self.bots.len() {
            let friends = &self.bots.friends[bot];
            let theirs = friends.iter().map(|&friend| self.bots.level[friend as usize]).sum::<f64>();
            let behind = (theirs / friends.len().max(1) as f64 - self.bots.level[bot]).max(0.0);
            let envy = if self.config.switches.envy { self.bots.envy[bot] } else { 0.0 };
            self.bots.desired_level[bot] = (self.bots.ceiling[bot] + envy * behind).min(TOP_LEVEL);
        }
    }

    /// Насколько бот хочет эту потребность при своём желаемом уровне.
    pub(crate) fn within_ceiling(&self, need: Need, bot: usize) -> f64 {
        if self.config.switches.ceiling { within(self.bots.desired_level[bot], need.number()) } else { 1.0 }
    }

    /// Что держит бота: закрыто всё, чего он хочет, или не хватает хотя бы половины одной потребности.
    pub fn hold(&self, bot: usize) -> Hold {
        const MISSING: f64 = 0.5;
        let desired = if self.config.switches.ceiling { self.bots.desired_level[bot] } else { TOP_LEVEL };
        let missing: f64 =
            self.closed_needs(bot).map(|(number, closed)| (within(desired, number) - closed).max(0.0)).sum();
        if missing < MISSING { Hold::Ceiling } else { Hold::Wallet }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Good;
    use crate::config::default_config;
    use crate::goals::correlation;
    use crate::goods::{Goods, UNIT, basics};

    /// Мир с телефонами, где у всех закрыты все потребности.
    fn world() -> World {
        let mut config = default_config();
        config.phones.available_from = 1;
        let mut world = World::new(config).unwrap();
        world.day = 1;
        for satisfaction in &mut world.bots.satisfaction {
            satisfaction.fill(1.0);
        }
        world
    }

    fn desires(world: &World, bot: usize) -> [f64; Need::COUNT] {
        Need::ALL.map(|need| world.bots.desire[need as usize][bot])
    }

    #[test]
    fn level_is_the_sum_of_closed_needs() {
        let mut world = world();
        world.review_levels();
        assert_eq!(world.bots.level[0], 10.0);
        // Треть порога – закрыто на треть, а выше порога разницы уже нет.
        world.bots.satisfaction[Need::Pleasure as usize][0] = world.config.needs.threshold / 3.0;
        world.bots.satisfaction[Need::Comfort as usize][0] = world.config.needs.threshold;
        // Денег на половину запаса.
        world.bots.essential_spending[0] = world.money(0) as f64 / 90.0;
        world.review_levels();
        assert!((world.bots.level[0] - (10.0 - 2.0 / 3.0 - 0.5)).abs() < 1e-9);
    }

    /// Первая причина – сам потолок: выше него бот не хочет ничего, граница мягкая.
    #[test]
    fn nothing_is_wanted_above_the_ceiling() {
        let mut world = world();
        world.bots.envy.fill(0.0);
        world.bots.ceiling[0] = 7.25;
        world.review_desires();
        // Еда, одежда, дом, здоровье, связь, удобство, радость, развитие, статус.
        assert_eq!(desires(&world, 0), [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.25, 0.0, 0.0]);
        world.bots.ceiling[0] = 1.0;
        world.review_desires();
        assert_eq!(desires(&world, 0), [1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        world.config.switches.ceiling = false;
        world.review_desires();
        assert_eq!(desires(&world, 0), [1.0; Need::COUNT]);
    }

    /// Вторая причина – знакомые. Зависть поднимает желания отстающего и не трогает того, кто живёт лучше.
    #[test]
    fn envy_raises_desires_only_of_those_who_lag_behind() {
        let desired = |envy: f64, own: f64, theirs: f64| {
            let mut world = world();
            world.bots.ceiling.fill(5.0);
            world.bots.envy.fill(envy);
            for bot in 0..world.bots.len() {
                let closed = if bot == 0 { own } else { theirs };
                for satisfaction in &mut world.bots.satisfaction {
                    satisfaction[bot] = closed * world.config.needs.threshold;
                }
            }
            world.config.switches.reserve = false;
            world.review_levels();
            world.bots.desired_level[0]
        };
        // Девять потребностей: у бота закрыта треть каждой, у знакомых – две трети.
        assert!((desired(0.5, 1.0 / 3.0, 2.0 / 3.0) - 6.5).abs() < 1e-9);
        assert_eq!(desired(0.0, 1.0 / 3.0, 2.0 / 3.0), 5.0);
        assert_eq!(desired(1.0, 2.0 / 3.0, 1.0 / 3.0), 5.0, "зависть не опускает желания");
        let mut calm = world();
        calm.config.switches.envy = false;
        calm.bots.satisfaction[Need::Food as usize][0] = 0.0;
        calm.review_levels();
        assert_eq!(calm.bots.desired_level[0], calm.bots.ceiling[0]);
    }

    /// Телефон закрывает 6-ю, 8-ю и 10-ю потребности. Скромному он нужен только ради связи.
    #[test]
    fn phone_counts_only_for_what_is_within_the_ceiling() {
        let mut world = world();
        world.bots.envy.fill(0.0);
        world.bots.satisfaction[Need::Pleasure as usize].fill(0.0);
        let mut benefit = |ceiling: f64| {
            world.bots.ceiling[0] = ceiling;
            world.review_desires();
            world.phone_benefit(0, 1.0)
        };
        let [none, talk, joy, status] = [5.0, 6.0, 8.0, 10.0].map(&mut benefit);
        assert_eq!(none, 0.0);
        assert!(talk > 0.0 && joy > talk && status > joy, "{talk} {joy} {status}");
    }

    /// Потолок не мешает вкладываться в дело: инструменты и уроки ради дохода нужны и самому скромному.
    #[test]
    fn modest_bot_still_invests_in_work() {
        let mut world = world();
        world.goods = Goods::new(world.bots.len(), basics(3 * UNIT, 0, 0));
        world.bots.envy.fill(0.0);
        world.bots.ceiling[0] = 1.0;
        world.bots.profession[0] = Good::Food;
        world.bots.labor[0] = 1.0;
        (world.bots.sales[0], world.bots.capacity[0]) = (3.0, 3.0);
        world.review_desires();
        let shopper = crate::choice::Shopper::plain(0);
        assert_eq!(world.worth(Good::Clothes, &shopper, 1.0), 0.0);
        assert_eq!(world.worth(Good::Housing, &shopper, 1.0), 0.0);
        assert!(world.lesson_worth(&shopper) > 0.0);
        assert!(world.profitable_tools(0, world.market_price[Good::Tools as usize]) > 0);
        // И лечиться он будет, но только чтобы не терять доход.
        world.bots.illness[0] = 1.0;
        world.bots.income[0] = 0.0;
        assert_eq!(world.medicine_worth(&shopper), 0.0);
        world.bots.income[0] = 700.0;
        assert!(world.medicine_worth(&shopper) > 0.0);
    }

    #[test]
    fn content_bot_is_held_by_its_ceiling_and_a_poor_one_by_the_wallet() {
        let mut world = world();
        world.bots.envy.fill(0.0);
        world.bots.ceiling[0] = 7.0;
        world.review_desires();
        assert_eq!(world.hold(0), Hold::Ceiling);
        world.bots.satisfaction[Need::Status as usize][0] = 0.0;
        assert_eq!(world.hold(0), Hold::Ceiling, "статус этому боту не нужен");
        world.bots.satisfaction[Need::Comfort as usize][0] = 0.0;
        assert_eq!(world.hold(0), Hold::Wallet);
    }

    #[test]
    fn ceiling_is_bell_shaped_and_independent() {
        let world = World::new(default_config()).unwrap();
        let ceiling = &world.bots.ceiling;
        let mean = ceiling.iter().sum::<f64>() / ceiling.len() as f64;
        assert!((mean - 7.9).abs() < 0.25, "{mean}");
        assert!(ceiling.iter().all(|value| (LOWEST_CEILING..=TOP_LEVEL).contains(value)));
        for other in [&world.bots.ambition, &world.bots.frugality, &world.bots.envy] {
            assert!(correlation(ceiling, other).abs() < 0.1);
        }
    }
}
