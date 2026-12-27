//! Телефон: сколько служит, как его делают и сколько на него готовы копить (раздел 4 описания).

use crate::choice::Shopper;
use crate::goods::{Qty, UNIT, to_qty, to_units};
use crate::rng::Purpose;
use crate::{Good, Money, SimError, World, math};

/// Что мешает боту без телефона его купить. На мир не влияет, нужно только для отчётов.
#[derive(Clone, Copy, Debug)]
pub struct PhoneBarrier {
    pub reason: PhoneReason,
    /// На что бот копит.
    pub goal: Option<Good>,
    /// Сколько он может откладывать в день.
    pub pace: Money,
    /// Самый дешёвый телефон на рынке. `None` – никто не продаёт.
    pub cheapest: Option<f64>,
    /// Насколько хочется простой телефон: 1 – ради него бот готов копить наибольший срок.
    pub want: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhoneReason {
    /// Не слышал о телефонах или ещё не решился.
    NotReady,
    NoOffers,
    /// Самый дешёвый не купить, даже если копить наибольший срок.
    TooDear,
    /// Скопить можно, но телефон не стоит для бота своих денег.
    WeakWant,
    /// Телефон стоит своих денег, но копит бот на другое.
    OtherGoal,
    Saving,
    /// Ничто не мешает: ждёт дня пересмотра или не встретил подходящего.
    Nothing,
}

impl PhoneReason {
    pub const ALL: [Self; 7] = [
        Self::NotReady,
        Self::NoOffers,
        Self::TooDear,
        Self::WeakWant,
        Self::OtherGoal,
        Self::Saving,
        Self::Nothing,
    ];

    /// Имя в CSV.
    pub fn key(self) -> &'static str {
        match self {
            Self::NotReady => "not_ready",
            Self::NoOffers => "no_offers",
            Self::TooDear => "too_dear",
            Self::WeakWant => "weak_want",
            Self::OtherGoal => "other_goal",
            Self::Saving => "saving",
            Self::Nothing => "nothing",
        }
    }
}

impl World {
    /// Все телефоны, которые остались на рынке к вечеру: цена и качество.
    pub fn phone_offers(&self) -> Vec<(f64, f64)> {
        let good = Good::Phones;
        let sellers = (0..self.bots.len()).filter(|&bot| self.has_goods(good, bot));
        sellers.map(|bot| (self.price(good, bot), self.goods.shop_quality(good, bot))).collect()
    }

    /// Почему у бота нет телефона. `None` – телефон есть. `offers` – из `phone_offers`.
    pub fn phone_barrier(&self, bot: usize, offers: &[(f64, f64)]) -> Option<PhoneBarrier> {
        if self.has_phone(bot) || self.goods.own(Good::Phones, bot) >= UNIT {
            return None;
        }
        let usual = self.budget(bot, self.config.market.daily_share);
        let savings = &self.bots.need_savings[bot];
        let pace = self.pace(bot, usual);
        let limit = savings.amount as f64 + pace as f64 * self.config.market.max_saving_days;
        let shopper = Shopper { pace: pace as f64, limit, ..Shopper::plain(bot) };
        let cheapest = offers.iter().map(|offer| offer.0).min_by(f64::total_cmp);
        let is_worth = |&(price, quality): &(f64, f64)| {
            price <= limit && self.worth(Good::Phones, &shopper, quality) > price
        };
        let reason = if !self.is_ready_for_phone(bot) {
            PhoneReason::NotReady
        } else if savings.goal == Some(Good::Phones) {
            PhoneReason::Saving
        } else if cheapest.is_none() {
            PhoneReason::NoOffers
        } else if cheapest.is_some_and(|price| price > limit) {
            PhoneReason::TooDear
        } else if !offers.iter().any(is_worth) {
            PhoneReason::WeakWant
        } else if savings.goal.is_some() {
            PhoneReason::OtherGoal
        } else {
            PhoneReason::Nothing
        };
        let want = self.phone_gain(bot, 1.0) / self.config.phones.full_want;
        Some(PhoneBarrier { reason, goal: savings.goal, pace, cheapest, want })
    }
}

impl World {
    /// Есть ли у бота работающий телефон. Купленный сегодня начинает работать вечером,
    /// поэтому порядок покупателей не влияет на то, что они видят у знакомых.
    pub fn has_phone(&self, bot: usize) -> bool {
        self.bots.phone_left[bot] > 0
    }

    /// День пользования телефоном. Срок у каждого телефона свой и определяется при покупке.
    pub(crate) fn use_phone(&mut self, bot: usize) -> Result<bool, SimError> {
        if self.goods.own(Good::Phones, bot) < UNIT {
            return Ok(false);
        }
        if !self.has_phone(bot) || self.bots.phone_replaced[bot] {
            self.bots.phone_left[bot] = self.phone_life(bot);
            self.bots.phone_quality[bot] = self.goods.own_quality(Good::Phones, bot);
            self.bots.phone_replaced[bot] = false;
        }
        self.bots.phone_left[bot] -= 1;
        if !self.has_phone(bot) {
            self.goods.wear(Good::Phones, bot, UNIT)?;
        }
        Ok(true)
    }

    /// Новый телефон покупают вместо старого, даже если тот ещё цел. До вечера знакомые помнят старый.
    pub(crate) fn discard_old_phone(&mut self, good: Good, bot: usize) -> Result<(), SimError> {
        if good == Good::Phones && self.goods.own(good, bot) >= UNIT {
            self.goods.discard(good, bot, UNIT)?;
            self.bots.phone_replaced[bot] = true;
        }
        Ok(())
    }

    /// Доля знакомых с работающим телефоном, по вчерашнему вечеру.
    pub(crate) fn phone_share(&self, bot: usize) -> f64 {
        let friends = &self.bots.friends[bot];
        let owners = friends.iter().filter(|&&friend| self.has_phone(friend as usize)).count();
        owners as f64 / friends.len().max(1) as f64
    }

    /// Сколько статуса даёт телефон такого качества. Амбициозному – пока у знакомых нет такого же хорошего,
    /// завистливому – когда он не хуже, чем у знакомых. Малую разницу в качестве не замечают.
    pub(crate) fn phone_status(&self, bot: usize, quality: f64) -> f64 {
        let switches = &self.config.switches;
        let noticeable = self.config.quality.noticeable;
        let friends = &self.bots.friends[bot];
        let (mut as_good, mut matched) = (0u32, 0u32);
        for &friend in friends {
            let friend = friend as usize;
            if self.has_phone(friend) {
                let theirs = self.bots.phone_quality[friend];
                as_good += u32::from(theirs >= quality || theirs * noticeable > quality);
                matched += u32::from(quality >= theirs || quality * noticeable > theirs);
            }
        }
        let share = |count: u32| f64::from(count) / friends.len().max(1) as f64;
        let stand_out =
            if switches.standing_out { self.bots.ambition[bot] * (1.0 - share(as_good)) } else { 0.0 };
        let keep_up = if switches.envy { self.bots.envy[bot] * share(matched) } else { 0.0 };
        stand_out + keep_up
    }

    /// Раз в месяц, в свой день, бот может узнать о телефоне. Чем больше вокруг владельцев, тем скорее
    /// кто-то из них его покажет. Решительный может найти новинку и сам, иначе никто бы не начал.
    pub(crate) fn spread_news(&mut self) {
        if !self.config.switches.news || !self.is_available(Good::Phones) {
            return;
        }
        for bot in 0..self.bots.len() {
            if self.is_review_day(bot) && !self.bots.phone_known[bot] {
                let draw = self.rng(bot, Purpose::News).uniform();
                self.bots.phone_known[bot] = draw < self.news_chance(bot);
            }
        }
    }

    fn news_chance(&self, bot: usize) -> f64 {
        let phones = &self.config.phones;
        let friends = &self.bots.friends[bot];
        let owners = friends.iter().filter(|&&friend| self.has_phone(friend as usize)).count();
        // Каждый знакомый рассказывает независимо от других.
        let unseen = math::pow(1.0 - phones.friend_news, owners as f64);
        1.0 - unseen * (1.0 - phones.own_discovery * self.bots.resolve[bot])
    }

    /// Знает ли бот о телефоне. Без правила о новинке все узнают в день её появления.
    pub fn knows_phone(&self, bot: usize) -> bool {
        self.is_available(Good::Phones) && (self.bots.phone_known[bot] || !self.config.switches.news)
    }

    /// Раз в месяц, в свой день, бот решает, готов ли он к новинке. Решительный готов сразу,
    /// остальные ждут, пока её попробуют знакомые.
    pub(crate) fn consider_phones(&mut self) {
        if !self.config.switches.caution || !self.is_available(Good::Phones) {
            return;
        }
        for bot in 0..self.bots.len() {
            if self.is_review_day(bot) && self.knows_phone(bot) && !self.bots.phone_ready[bot] {
                let draw = self.rng(bot, Purpose::Novelty).uniform();
                self.bots.phone_ready[bot] = draw < self.novelty_chance(bot);
            }
        }
    }

    fn novelty_chance(&self, bot: usize) -> f64 {
        let resolve = self.bots.resolve[bot];
        resolve + (1.0 - resolve) * self.phone_share(bot)
    }

    pub(crate) fn is_ready_for_phone(&self, bot: usize) -> bool {
        self.knows_phone(bot) && (self.bots.phone_ready[bot] || !self.config.switches.caution)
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

    /// Хорошо ли берут телефоны и плохо ли. Продаж слишком мало, чтобы сравнивать их число с обычным,
    /// зато видно, забирают телефон сразу или он лежит готовый.
    pub(crate) fn phone_demand(&self, bot: usize, sold: Qty) -> (bool, bool) {
        let sold_out = sold > 0 && !self.has_goods(Good::Phones, bot);
        let lies = self.bots.unsold_days[Good::Phones as usize][bot]
            >= *self.config.pricing.search.review_days.get(Good::Phones);
        (sold_out, lies)
    }

    /// Через сколько дней товар считается залежалым.
    pub(crate) fn stale_days(&self, good: Good) -> u32 {
        match good {
            Good::Phones => self.config.phones.stale_days,
            _ => self.config.pricing.stale_days,
        }
    }

    /// Сколько дней бот готов копить: чем сильнее хочется, тем дольше.
    pub(crate) fn phone_patience(&self, bot: usize) -> f64 {
        let daily = self.benefit(Good::Phones, bot) / self.config.phones.lifetime;
        self.config.market.max_saving_days * (daily / self.config.phones.full_want).min(1.0)
    }

    /// За сколько дней бот судит о своём доходе.
    pub(crate) fn income_days(&self, bot: usize) -> u32 {
        match self.own_trade(bot) {
            Some(Good::Phones) => self.config.phones.income_days,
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
        for _ in 0..1500 {
            for (bot, life) in lives.iter_mut().enumerate().skip(1) {
                *life += u32::from(world.use_phone(bot).unwrap());
            }
        }
        world.goods.verify().unwrap();
        assert!((1..=300).all(|bot| world.goods.own(Good::Phones, bot) == 0 && !world.has_phone(bot)));
        let mean = f64::from(lives.iter().sum::<u32>()) / 300.0;
        assert!((mean - world.config.phones.lifetime).abs() < 40.0, "{mean}");
        let (shortest, longest) = (lives[1..].iter().min().unwrap(), lives.iter().max().unwrap());
        assert!(*shortest < 500 && *longest > 940, "{shortest} {longest}");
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
        world.enjoy(1, &mut gains, Good::Phones, 1.0);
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
        world.bots.work_days.fill(world.config.phones.income_days - 1);
        assert!(!world.is_decision_day(0) && world.is_decision_day(1));
        world.bots.work_days.fill(world.config.phones.income_days);
        assert!(world.is_decision_day(0));

        world.bots.income.fill(0.0);
        world.config.phones.income_days = 120;
        world.bots.work_days.fill(120);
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
        world.bots.satisfaction[Need::Status as usize].fill(0.0);
        world.bots.ambition.fill(0.5);
        world.bots.phone_ready.fill(true);
        world.bots.phone_known.fill(true);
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
        assert_eq!(days_to_buy(money, |w| w.config.phones.full_want = 4.0), None);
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
            world.update_prices(&earnings).unwrap();
        }
        assert!(world.price(Good::Phones, 0) < 0.95 * 1e7, "{}", world.price(Good::Phones, 0));
    }

    /// Мир, где у бота 1 телефон есть у `owners` знакомых из всех, а сам он без телефона.
    fn circle(owners: usize) -> World {
        let mut world = world();
        world.bots.satisfaction[Need::Status as usize].fill(0.0);
        for &friend in world.bots.friends[1].clone().iter().take(owners) {
            world.bots.phone_left[friend as usize] = 100;
        }
        world
    }

    #[test]
    fn standing_out_works_while_phones_are_rare_and_only_for_the_ambitious() {
        let status = |owners: usize, ambition: f64| {
            let mut world = circle(owners);
            world.config.switches.envy = false;
            world.bots.ambition[1] = ambition;
            world.bots.envy[1] = 1.0;
            world.phone_status(1, 1.0)
        };
        assert_eq!(status(0, 0.8), 0.8);
        assert!(status(6, 0.8) < status(3, 0.8) && status(3, 0.8) < 0.8);
        assert!(status(100, 0.8).abs() < 1e-12, "у всех есть – не выделиться");
        assert_eq!(status(0, 0.0), 0.0);
    }

    #[test]
    fn keeping_up_works_when_friends_have_phones_and_only_for_the_envious() {
        let status = |owners: usize, envy: f64| {
            let mut world = circle(owners);
            world.config.switches.standing_out = false;
            world.bots.ambition[1] = 1.0;
            world.bots.envy[1] = envy;
            world.phone_status(1, 1.0)
        };
        assert_eq!(status(0, 0.8), 0.0);
        assert!(status(6, 0.8) > status(3, 0.8) && status(3, 0.8) > 0.0);
        assert!((status(100, 0.8) - 0.8).abs() < 1e-12);
        assert_eq!(status(100, 0.0), 0.0);
    }

    /// Обе причины увеличивают срок, который бот готов копить. Без них остаётся одна польза.
    #[test]
    fn each_reason_adds_to_patience() {
        let patience = |standing_out: bool, envy: bool| {
            let mut world = circle(6);
            (world.config.switches.standing_out, world.config.switches.envy) = (standing_out, envy);
            (world.bots.ambition[1], world.bots.envy[1]) = (0.9, 0.9);
            world.phone_patience(1)
        };
        let utility = patience(false, false);
        assert!(utility > 0.0);
        assert!(patience(true, false) > utility && patience(false, true) > utility);
        assert!(patience(true, true) > patience(true, false).max(patience(false, true)));
    }

    /// Пока новинки ни у кого нет, решаются решительные. Чем больше владельцев вокруг, тем меньше нужна решимость.
    #[test]
    fn caution_depends_on_resolve_and_friends() {
        let ready = |owners: usize, resolve: f64| {
            let mut world = circle(owners);
            world.bots.resolve[1] = resolve;
            world.bots.review_day.fill(0);
            world.bots.phone_known.fill(true);
            (0..1000)
                .filter(|month| {
                    world.day = 750 + month * DAYS_PER_MONTH;
                    world.bots.phone_ready.fill(false);
                    world.consider_phones();
                    world.is_ready_for_phone(1)
                })
                .count()
        };
        assert_eq!([ready(0, 0.0), ready(0, 1.0), ready(100, 0.0)], [0, 1000, 1000]);
        assert!((ready(0, 0.3) as f64 / 1000.0 - 0.3).abs() < 0.05);
        assert!(ready(6, 0.3) > ready(0, 0.3) + 200);
    }

    #[test]
    fn bot_saves_only_after_it_has_decided() {
        let hesitant = |w: &mut World| {
            w.bots.phone_ready.fill(false);
            w.bots.resolve.fill(0.0);
        };
        assert_eq!(days_to_buy(300_000, hesitant), None);
        let reckless = |w: &mut World| {
            w.bots.phone_ready.fill(false);
            w.config.switches.caution = false;
        };
        assert!(days_to_buy(300_000, reckless).is_some());
    }

    /// Завистливость – отдельная черта: равномерная и не связанная ни с характером, ни с талантом, ни с деньгами.
    #[test]
    fn envy_is_uniform_and_independent() {
        let mut config = default_config();
        config.population = 20_000;
        let world = World::new(config).unwrap();
        let envy = &world.bots.envy;
        for group in 0..5 {
            let from = f64::from(group) / 5.0;
            let share = envy.iter().filter(|&&e| e >= from && e < from + 0.2).count() as f64 / 20_000.0;
            assert!((share - 0.2).abs() < 0.015, "{group}: {share}");
        }
        let money: Vec<f64> = world.bot_money().iter().map(|&money| money as f64).collect();
        let others = [&world.bots.resolve, &world.bots.ambition, &money];
        for other in others.into_iter().chain(&world.bots.talent) {
            assert!(crate::goals::correlation(envy, other).abs() < 0.03);
        }
    }

    /// Сколько ботов-двойников с `owners` знакомыми владельцами узнают о телефоне за месяц, из 4000.
    fn learned(owners: usize, resolve: f64) -> f64 {
        let mut world = circle(owners);
        world.bots.resolve[1] = resolve;
        world.bots.review_day.fill(0);
        let months = (0..4000).filter(|month| {
            world.day = 750 + month * DAYS_PER_MONTH;
            world.bots.phone_known.fill(false);
            world.spread_news();
            world.knows_phone(1)
        });
        months.count() as f64 / 4000.0
    }

    /// Чем больше знакомых владельцев, тем скорее узнаёшь. Без них новинку находят только решительные, и редко.
    #[test]
    fn news_comes_from_friends_or_own_search() {
        let phones = default_config().phones;
        assert_eq!(learned(0, 0.0), 0.0);
        assert!((learned(0, 1.0) - phones.own_discovery).abs() < 0.01);
        assert!((learned(1, 0.0) - phones.friend_news).abs() < 0.03);
        assert!((learned(3, 0.0) - (1.0 - math::pow(1.0 - phones.friend_news, 3.0))).abs() < 0.03);
    }

    #[test]
    fn bot_that_has_not_heard_does_not_save() {
        let unaware = |w: &mut World| w.bots.phone_known.fill(false);
        assert_eq!(days_to_buy(300_000, unaware), None);
        let old_news = |w: &mut World| {
            w.bots.phone_known.fill(false);
            w.config.switches.news = false;
        };
        assert!(days_to_buy(300_000, old_news).is_some());
    }

    #[test]
    fn future_master_knows_about_phones() {
        let mut world = world();
        assert!(!world.knows_phone(1));
        world.change_profession(1, Good::Phones).unwrap();
        assert!(world.knows_phone(1) && !world.knows_phone(2));
    }

    /// Одного владельца хватает, чтобы новость разошлась по всей карте, даже если сам никто её не находит.
    #[test]
    fn news_needs_a_first_owner() {
        let known_after_two_years = |owners: usize| {
            let mut world = circle(owners);
            world.config.phones.own_discovery = 0.0;
            world.config.goods.phones.output = 1e-6;
            world.bots.profession[0] = Good::Food;
            for _ in 0..24 * DAYS_PER_MONTH {
                world.day += 1;
                world.spread_news();
                // Кто узнал, тот сразу и купил.
                for bot in 0..world.bots.len() {
                    if world.bots.phone_known[bot] {
                        world.bots.phone_left[bot] = 100;
                    }
                }
            }
            world.bots.phone_known.iter().filter(|&&known| known).count()
        };
        assert_eq!(known_after_two_years(0), 0);
        assert!(known_after_two_years(1) > 900, "{}", known_after_two_years(1));
    }

    /// Мир, где у всех знакомых бота 1 телефоны качества `theirs`.
    fn among_equals(theirs: f64) -> World {
        let mut world = circle(100);
        world.bots.phone_quality.fill(theirs);
        (world.bots.ambition[1], world.bots.envy[1]) = (0.8, 0.6);
        world
    }

    /// Выделиться можно и тогда, когда телефон есть у всех: нужен заметно лучший.
    #[test]
    fn better_phone_stands_out() {
        let mut world = among_equals(2.0);
        world.config.switches.envy = false;
        let status = |quality| world.phone_status(1, quality);
        assert_eq!([status(1.0), status(2.0), status(2.9)], [0.0; 3]);
        assert_eq!([status(3.0), status(9.0)], [0.8; 2]);
    }

    /// Худший телефон не помогает не отстать, а лучший помогает не больше, чем такой же.
    #[test]
    fn worse_phone_does_not_keep_up() {
        let mut world = among_equals(3.0);
        world.config.switches.standing_out = false;
        let status = |quality| world.phone_status(1, quality);
        assert_eq!([status(1.0), status(2.0)], [0.0; 2]);
        assert_eq!([status(2.1), status(3.0), status(9.0)], [0.6; 3]);
    }

    /// Телефон прежний, а знакомые купили лучшие: статус уходит, и новый телефон становится нужнее.
    /// Каждая причина действует и сама по себе.
    #[test]
    fn friends_upgrades_make_the_old_phone_worse() {
        let gain = |theirs: f64, standing_out: bool, envy: bool| {
            let mut world = among_equals(theirs);
            (world.config.switches.standing_out, world.config.switches.envy) = (standing_out, envy);
            world.goods.produce(Good::Phones, 0, UNIT).unwrap();
            world.goods.hand_over(Good::Phones, 0, 1, UNIT).unwrap();
            world.bots.phone_left[1] = world.config.phones.lifetime as u32;
            world.phone_gain(1, 4.0)
        };
        let utility = gain(1.0, false, false);
        assert!(utility > 0.0 && (gain(4.0, false, false) - utility).abs() < 1e-12);
        assert!(gain(4.0, false, true) > gain(1.0, false, true), "зависть");
        assert!(gain(1.0, true, false) > utility, "желание выделиться");
        assert!(gain(4.0, true, false) < gain(1.0, true, false), "среди таких же не выделиться");
    }
}
