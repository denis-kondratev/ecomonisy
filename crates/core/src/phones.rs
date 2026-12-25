//! Телефон: сколько служит, как его делают и сколько на него готовы копить (раздел 4 описания).

use crate::goods::{Qty, UNIT, to_qty, to_units};
use crate::rng::Purpose;
use crate::{Good, SimError, World};

impl World {
    /// Есть ли у бота работающий телефон. Купленный сегодня начинает работать вечером,
    /// поэтому порядок покупателей не влияет на то, что они видят у знакомых.
    pub(crate) fn has_phone(&self, bot: usize) -> bool {
        self.bots.phone_left[bot] > 0
    }

    /// День пользования телефоном. Срок у каждого телефона свой и определяется при покупке.
    pub(crate) fn use_phone(&mut self, bot: usize) -> Result<bool, SimError> {
        if self.goods.own(Good::Phones, bot) < UNIT {
            return Ok(false);
        }
        if !self.has_phone(bot) {
            self.bots.phone_left[bot] = self.phone_life(bot);
        }
        self.bots.phone_left[bot] -= 1;
        if !self.has_phone(bot) {
            self.goods.wear(Good::Phones, bot, UNIT)?;
        }
        Ok(true)
    }

    fn phone_life(&self, bot: usize) -> u32 {
        let config = &self.config.phones;
        let shift = self.rng(bot, Purpose::PhoneLife).normal() * config.lifetime_deviation;
        (config.lifetime + shift).round().max(1.0) as u32
    }

    /// Телефон делают около полутора месяцев, а количество считается в тысячных долях.
    /// Остаток от округления переносим на завтра, иначе слабый мастер терял бы заметную часть труда.
    pub(crate) fn phone_progress(&mut self, bot: usize, output: f64) -> Qty {
        let exact = output + self.bots.phone_rest[bot];
        let done = to_qty(exact);
        self.bots.phone_rest[bot] = exact - to_units(done);
        done
    }

    /// Сколько дней бот готов копить: чем сильнее хочется, тем дольше.
    pub(crate) fn phone_patience(&self, bot: usize) -> f64 {
        let daily = self.benefit(Good::Phones, bot) / self.config.phones.lifetime;
        self.config.market.max_saving_days * (daily / self.config.phones.full_want).min(1.0)
    }

    /// За сколько дней бот судит о своём доходе.
    pub(crate) fn income_days(&self, bot: usize) -> u32 {
        match self.bots.profession[bot] {
            Good::Phones => self.config.phones.income_days,
            _ => self.config.pricing.income_days,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::goods::basics;
    use crate::needs::Need;
    use crate::{DAYS_PER_MONTH, DAYS_PER_YEAR};

    const PHONES: usize = Good::Phones as usize;

    /// Телефоны уже появились, все сыты и одеты, бот 0 – мастер с обычными инструментами.
    fn world() -> World {
        let mut world = World::new(default_config()).unwrap();
        world.day = world.config.phones.available_from;
        world.goods = Goods::new(world.bots.len(), basics(3 * UNIT, 100 * UNIT, 8 * UNIT));
        world.bots.profession[0] = Good::Phones;
        world.bots.talent[PHONES][0] = 1.0;
        for need in [Need::Food, Need::Clothes, Need::Pleasure] {
            world.bots.satisfaction[need as usize].fill(1.0);
        }
        world.bots.satisfaction[Need::Connection as usize].fill(0.0);
        world
    }

    #[test]
    fn phones_appear_in_the_third_year() {
        let mut world = World::new(default_config()).unwrap();
        for _ in 0..2 * DAYS_PER_YEAR {
            world.step().unwrap();
            assert_eq!(world.goods.flows(Good::Phones).produced, 0);
            assert!(!world.bots.profession.contains(&Good::Phones));
        }
        assert_eq!(world.stats().goods[PHONES].price, None);
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
        }
        let stats = world.stats();
        assert!(stats.goods[PHONES].workers > 0 && stats.goods[PHONES].price.is_some());
        assert!(stats.phone_owners > 50, "{}", stats.phone_owners);
        let owned = (0..world.bots.len()).map(|bot| world.goods.own(Good::Phones, bot));
        assert!(owned.clone().all(|qty| qty == 0 || qty == UNIT), "больше одного никому не нужно");
        assert_eq!(owned.sum::<Qty>(), Qty::from(stats.phone_owners) * UNIT);
    }

    /// Каждый служит около двух лет, но свой срок, а потом исчезает и из запасов.
    #[test]
    fn phones_break_after_their_own_time() {
        let mut world = world();
        for bot in 1..=300 {
            world.goods.produce(Good::Phones, 0, UNIT).unwrap();
            world.goods.hand_over(Good::Phones, 0, bot, UNIT).unwrap();
        }
        let mut lives = vec![0; 301];
        for _ in 0..1200 {
            for (bot, life) in lives.iter_mut().enumerate().skip(1) {
                *life += u32::from(world.use_phone(bot).unwrap());
            }
        }
        world.goods.verify().unwrap();
        assert!((1..=300).all(|bot| world.goods.own(Good::Phones, bot) == 0 && !world.has_phone(bot)));
        let mean = f64::from(lives.iter().sum::<u32>()) / 300.0;
        assert!((mean - world.config.phones.lifetime).abs() < 20.0, "{mean}");
        let (shortest, longest) = (lives[1..].iter().min().unwrap(), lives.iter().max().unwrap());
        assert!(*shortest < 600 && *longest > 840 && *shortest > 300, "{shortest} {longest}");
    }

    #[test]
    fn working_phone_satisfies_two_needs() {
        let mut world = world();
        world.goods.produce(Good::Phones, 0, UNIT).unwrap();
        world.goods.hand_over(Good::Phones, 0, 1, UNIT).unwrap();
        world.bots.satisfaction[Need::Pleasure as usize].fill(0.5);
        for _ in 0..40 {
            world.goods.forage(Good::Food, 1, UNIT).unwrap();
            world.consume().unwrap();
        }
        let level = |need: Need, bot: usize| world.bots.satisfaction[need as usize][bot];
        assert_eq!([level(Need::Connection, 1), level(Need::Connection, 2)], [1.0, 0.0]);
        let mut gains = crate::needs::Effects::default();
        world.enjoy(&mut gains, Good::Phones, 1.0);
        assert!(gains[Need::Connection as usize] > 0.0 && gains[Need::Pleasure as usize] > 0.0);
        assert!(world.bot(1).has_phone && !world.bot(2).has_phone);
    }

    /// Двадцать дней выпуска – меньше половины телефона. Склад не должен остановить мастера на середине.
    #[test]
    fn master_finishes_phones_and_stops_with_a_full_workshop() {
        let mut world = world();
        world.config.switches.tool_wear = false;
        let daily = world.full_output(0);
        assert!(daily * world.config.production.max_stock_days < 0.5);
        let mut days = 0;
        while !world.has_goods(Good::Phones, 0) {
            world.produce().unwrap();
            days += 1;
        }
        assert_eq!(days, ((1.0 - 0.0005) / daily).ceil() as u32);
        for _ in 0..200 {
            world.produce().unwrap();
        }
        let stock = world.goods.shop(Good::Phones, 0);
        assert!((2 * UNIT..2 * UNIT + 50).contains(&stock), "{stock}");
        assert_eq!(world.bots.labor[0], 0.0);
        world.goods.verify().unwrap();
    }

    /// За день слабый мастер делает 2,4 тысячных телефона. Округление не отнимает у него пятую часть труда.
    #[test]
    fn rounding_does_not_steal_work() {
        let mut world = world();
        let total: Qty = (0..1000).map(|_| world.phone_progress(0, 0.0024)).sum();
        assert_eq!(total, 2400);
    }

    #[test]
    fn unfinished_phone_is_lost_when_the_master_leaves() {
        let mut world = world();
        world.goods.produce(Good::Phones, 0, UNIT + 400).unwrap();
        world.change_profession(0, Good::Food).unwrap();
        world.goods.verify().unwrap();
        assert_eq!(world.goods.shop(Good::Phones, 0), UNIT, "готовый распродаст");
        assert_eq!(world.goods.own(Good::Phones, 0), 0, "0,4 телефона никому не нужны");
        assert_eq!(world.goods.flows(Good::Phones).lost, 400);
    }

    /// Телефон продаётся раз в месяц-два: по одному пустому месяцу мастер не судит.
    #[test]
    fn master_is_patient_about_income() {
        let mut world = world();
        world.bots.review_day.fill(0);
        world.day = 750;
        world.bots.work_days.fill(2 * DAYS_PER_MONTH);
        assert!(!world.is_decision_day(0) && world.is_decision_day(1));
        world.bots.work_days.fill(world.config.phones.income_days);
        assert!(world.is_decision_day(0));

        world.bots.income.fill(0.0);
        world.bots.income_today.fill(12_000.0);
        world.update_incomes();
        assert_eq!([world.bots.income[0], world.bots.income[1]], [100.0, 400.0]);
    }

    /// Покупатель 1 с деньгами `money` ходит на рынок, где мастер всегда держит телефон.
    fn days_to_buy(money: i64, change: fn(&mut World)) -> Option<u32> {
        let mut config = default_config();
        config.population = 2;
        config.initial_money.mean = money;
        config.initial_money.deviation = 0;
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(2, basics(3 * UNIT, 100 * UNIT, 8 * UNIT));
        world.goods.produce(Good::Phones, 0, UNIT).unwrap();
        world.bots.profession = vec![Good::Phones, Good::Food];
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.satisfaction[Need::Connection as usize].fill(0.0);
        change(&mut world);
        let start = world.config.phones.available_from.next_multiple_of(DAYS_PER_MONTH);
        world.bots.review_day.fill(0);
        (0..360).find(|day| {
            world.day = start + day;
            let mut fair = world.open_fair();
            let mut rng = world.rng(1, Purpose::Offers);
            world.go_shopping(1, &mut fair, &mut rng).unwrap();
            world.ledger.verify().unwrap();
            world.goods.own(Good::Phones, 1) > 0
        })
    }

    #[test]
    fn phone_is_saved_for_and_richer_bots_get_it_sooner() {
        let (rich, richer) = (days_to_buy(300_000, |_| {}).unwrap(), days_to_buy(600_000, |_| {}).unwrap());
        assert!(richer < rich && richer > 1, "{richer} {rich}");
        assert_eq!(days_to_buy(20_000, |_| {}), None, "бедному копить дольше, чем хочется");
    }

    /// Чем нужнее вещь, тем дольше бот согласен копить.
    #[test]
    fn stronger_want_means_longer_saving() {
        let money = 100_000;
        assert_eq!(days_to_buy(money, |w| w.config.phones.full_want = 1.0), None);
        assert!(days_to_buy(money, |w| w.config.phones.full_want = 0.1).is_some());

        let world = world();
        let mut content = world.clone();
        content.bots.satisfaction[Need::Connection as usize].fill(1.0);
        assert!(content.phone_patience(1) < world.phone_patience(1) / 2.0);
    }

    /// Одежда не должна всегда съедать бюджет раньше телефона, даже если гардероб пуст.
    #[test]
    fn clothes_do_not_always_come_first() {
        let days = days_to_buy(300_000, |w| {
            w.goods = Goods::new(2, basics(3 * UNIT, 0, 8 * UNIT));
            w.goods.produce(Good::Phones, 0, UNIT).unwrap();
            w.goods.produce(Good::Clothes, 0, 1000 * UNIT).unwrap();
            w.bots.satisfaction[Need::Clothes as usize].fill(0.3);
        });
        assert!(days.is_some());
    }

    /// Непроданный телефон дешевеет, пока его не смогут купить: недостижимая цена не навсегда.
    #[test]
    fn unsold_phone_gets_cheaper() {
        let mut world = world();
        world.bots.price[PHONES].fill(1e7);
        world.goods.produce(Good::Phones, 0, 2 * UNIT).unwrap();
        for _ in 0..DAYS_PER_YEAR {
            world.day += 1;
            let earnings = world.earnings();
            world.update_prices(&earnings);
        }
        assert!(world.price(Good::Phones, 0) < 0.95 * 1e7, "{}", world.price(Good::Phones, 0));
    }
}
