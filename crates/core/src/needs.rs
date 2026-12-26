//! Потребление, удовлетворённость и натуральное хозяйство (раздел 4 описания).

use crate::goods::{Qty, to_qty, to_units};
use crate::{Good, SimError, World};

/// Потребности, для которых в мире есть товары, снизу вверх (раздел 4 описания).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Need {
    Food,
    Clothes,
    Housing,
    Health,
    /// Связь с другими.
    Connection,
    /// Удобство.
    Comfort,
    Pleasure,
    /// Развитие: уроки.
    Development,
    Status,
}

impl Need {
    pub const COUNT: usize = 9;
    pub const ALL: [Self; Self::COUNT] = [
        Self::Food,
        Self::Clothes,
        Self::Housing,
        Self::Health,
        Self::Connection,
        Self::Comfort,
        Self::Pleasure,
        Self::Development,
        Self::Status,
    ];
}

impl Need {
    /// Место в полном списке потребностей. Запас денег, пятый, здесь не хранится: он виден по деньгам.
    pub fn number(self) -> f64 {
        match self {
            Self::Food => 1.0,
            Self::Clothes => 2.0,
            Self::Housing => 3.0,
            Self::Health => 4.0,
            Self::Connection => 6.0,
            Self::Comfort => 7.0,
            Self::Pleasure => 8.0,
            Self::Development => 9.0,
            Self::Status => 10.0,
        }
    }

    /// Выше запаса денег – то, без чего можно прожить.
    pub fn is_above_reserve(self) -> bool {
        !matches!(self, Self::Food | Self::Clothes | Self::Housing | Self::Health)
    }
}

/// Прирост удовлетворённости по каждой потребности. Одна вещь может закрывать несколько.
pub(crate) type Effects = [f64; Need::COUNT];

/// Товары, которые бот покупает для себя.
pub(crate) const PERSONAL: [Good; 8] = [
    Good::Food,
    Good::Clothes,
    Good::Shows,
    Good::Phones,
    Good::Housing,
    Good::Furniture,
    Good::Medicine,
    Good::Lessons,
];

impl World {
    /// Производитель еды сначала ест своё и продаёт остальное, в том числе остатки от прошлой профессии.
    /// Ограничений нет: голодать рядом с полным складом незачем. Свои вещи он берёт уже на рынке,
    /// из общего бюджета.
    pub(crate) fn take_own_food(&mut self) -> Result<(), SimError> {
        for bot in 0..self.bots.len() {
            let price = self.local_price(Good::Food, bot);
            let wanted = self.wanted(Good::Food, bot).min(self.goods.shop(Good::Food, bot));
            let qty = self.whole_lots(Good::Food, wanted);
            self.goods.hand_over(Good::Food, bot, bot, qty)?;
            if self.bots.profession[bot] == Good::Food {
                self.bots.price_search[bot].record_own_use(qty);
                self.bots.taken_today[bot] += qty;
            }
            // Свой товар – тоже доход, иначе фермер казался бы беднее, чем он есть.
            let value = to_units(qty) * price;
            self.bots.income_today[bot] += value;
            self.charge_cargo(Good::Food, bot, qty);
            self.note_cargo_sale(Good::Food, bot, value);
            self.note_own_use(Good::Food, bot, qty, value);
        }
        Ok(())
    }

    /// Сколько не хватает до желаемого личного запаса.
    pub(crate) fn wanted(&self, good: Good, bot: usize) -> Qty {
        let consumption = &self.config.consumption;
        let target = match good {
            Good::Food => to_qty(consumption.food_per_day * consumption.food_stock_days),
            Good::Clothes => to_qty(consumption.wardrobe),
            Good::Tools | Good::Trade => 0,
            Good::Shows => to_qty(f64::from(u8::from(self.wants_show(bot)))),
            Good::Phones => to_qty(f64::from(u8::from(self.is_ready_for_phone(bot)))),
            // Сколько чужой работы стоит купить, зависит от цены: это решается у прилавка.
            Good::Housing | Good::Medicine | Good::Lessons => 0,
            Good::Furniture => to_qty(self.room_for(good, bot)),
        };
        (target - self.goods.own(good, bot)).max(0)
    }

    /// Бот снова идёт на выступление, когда радость от прошлого почти прошла: польза билета должна
    /// поместиться целиком. Голодному не до развлечений.
    fn wants_show(&self, bot: usize) -> bool {
        // Радость убывает долями, поэтому сравниваем с запасом на ошибку округления.
        const ROUNDING: f64 = 1e-9;
        let pleasure = &self.config.needs.pleasure;
        let left = (self.bots.satisfaction[Need::Pleasure as usize][bot] - pleasure.decay).max(0.0);
        self.is_available(Good::Shows) && !self.is_hungry(bot) && left + pleasure.effect <= 1.0 + ROUNDING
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
        let decay = Need::ALL.map(|need| self.config.needs.decay(need));
        for bot in 0..self.bots.len() {
            self.forage_if_destitute(bot)?;

            let mut gains = Effects::default();
            let eaten = self.goods.own(Good::Food, bot).min(daily_food);
            self.goods.consume(Good::Food, bot, eaten)?;
            self.enjoy(bot, &mut gains, Good::Food, eaten as f64 / daily_food as f64);

            let clothes = self.goods.own(Good::Clothes, bot);
            self.enjoy(bot, &mut gains, Good::Clothes, (clothes as f64 / wardrobe as f64).min(1.0));
            let worn = ((clothes as f64 * consumption.clothes_wear).ceil() as Qty).min(clothes);
            self.goods.wear(Good::Clothes, bot, worn)?;

            self.live_at_home(bot, &mut gains)?;
            self.enjoy(bot, &mut gains, Good::Lessons, to_units(self.goods.own(Good::Lessons, bot)));

            // Билет действует в день покупки.
            let tickets = self.goods.own(Good::Shows, bot);
            self.goods.consume(Good::Shows, bot, tickets)?;
            self.enjoy(bot, &mut gains, Good::Shows, to_units(tickets));
            if self.use_phone(bot)? {
                self.enjoy(bot, &mut gains, Good::Phones, 1.0);
            }
            if self.config.switches.quality {
                self.keep_afterglow(bot, &mut gains, tickets > 0);
            }
            self.satisfy(bot, &gains, &decay);
        }
        Ok(())
    }

    /// Вечером непроданные места в зале и непроданное время пропадают.
    pub(crate) fn close_services(&mut self) -> Result<(), SimError> {
        for good in Good::ALL.into_iter().filter(|good| good.is_service()) {
            for bot in 0..self.bots.len() {
                let unsold = self.goods.shop(good, bot);
                self.goods.lose(good, bot, unsold)?;
            }
        }
        Ok(())
    }

    /// Что даёт боту дневная норма товара с тем качеством, которое у него есть. Инструменты потребностей не закрывают.
    pub(crate) fn effects(&self, good: Good, bot: usize) -> Effects {
        self.effects_of(good, bot, self.goods.own_quality(good, bot))
    }

    /// Почти все товары закрывают одну потребность. `None` – ни одной или сразу несколько, как телефон.
    fn single_effect(&self, good: Good, quality: f64) -> Option<(Need, f64)> {
        let needs = &self.config.needs;
        match good {
            Good::Food => Some((Need::Food, needs.food.effect)),
            Good::Clothes => Some((Need::Clothes, needs.clothes.effect * Self::usefulness(quality))),
            Good::Lessons => Some((Need::Development, needs.development.effect)),
            Good::Furniture => Some((Need::Comfort, needs.comfort.effect * Self::usefulness(quality))),
            Good::Shows => Some((Need::Pleasure, needs.pleasure.effect * Self::usefulness(quality))),
            Good::Tools | Good::Housing | Good::Medicine | Good::Phones | Good::Trade => None,
        }
    }

    /// То же для вещи любого качества. Статус даёт не само качество, а сравнение со знакомыми.
    fn effects_of(&self, good: Good, bot: usize, quality: f64) -> Effects {
        let mut effects = Effects::default();
        if let Some((need, effect)) = self.single_effect(good, quality) {
            effects[need as usize] = effect;
        } else if good == Good::Phones {
            let (needs, useful) = (&self.config.needs, Self::usefulness(quality));
            effects[Need::Connection as usize] = needs.connection.effect * useful;
            effects[Need::Pleasure as usize] = self.config.phones.pleasure * useful;
            effects[Need::Status as usize] = needs.status.effect * self.phone_status(bot, quality);
        }
        effects
    }

    /// Польза телефона за день. Связь и статус даёт только он, поэтому считаем их такими, какими они станут
    /// без телефона: иначе бот, у которого телефон сломался вчера, брал бы первый попавшийся.
    pub(crate) fn phone_benefit(&self, bot: usize, quality: f64) -> f64 {
        let needs = &self.config.needs;
        let useful = Self::usefulness(quality);
        let gate = |need: Need| {
            let lower = Need::ALL[..need as usize].iter().copied();
            let lower = lower.filter(|&need| need != Need::Connection && self.can_be_satisfied(need));
            1.0 - needs.order * self.openness(lower, bot)
        };
        let lone = |need: Need| match self.taste(need, bot) {
            0.0 => 0.0,
            taste => taste * gate(need) * self.satiety(bot),
        };
        let joy = 1.0 - self.after_decay(Need::Pleasure, bot);
        let status = lone(Need::Status);
        // Кому статус не нужен, тот к знакомым и не присматривается.
        let status =
            if status == 0.0 { 0.0 } else { needs.status.effect * self.phone_status(bot, quality) * status };
        needs.connection.effect * useful * lone(Need::Connection)
            + self.config.phones.pleasure * useful * lone(Need::Pleasure) * joy
            + status
    }

    /// Польза единицы товара такого качества, в тех же мерках, что и `benefit`.
    pub(crate) fn benefit_of(&self, good: Good, bot: usize, quality: f64) -> f64 {
        if good == Good::Phones {
            return self.phone_gain(bot, quality) * self.config.phones.lifetime;
        }
        if good == Good::Furniture {
            return self.money_benefit(good, bot, quality);
        }
        self.benefit(good, bot) * Self::usefulness(quality)
            / Self::usefulness(self.goods.own_quality(good, bot))
    }

    /// Добавляет пользу от сегодняшнего потребления. `share` – доля от дневной нормы.
    pub(crate) fn enjoy(&self, bot: usize, gains: &mut Effects, good: Good, share: f64) {
        if share == 0.0 {
            return;
        }
        let quality = self.goods.own_quality(good, bot);
        if let Some((need, effect)) = self.single_effect(good, quality) {
            gains[need as usize] += effect * share;
            return;
        }
        for (gain, effect) in gains.iter_mut().zip(self.effects_of(good, bot, quality)) {
            *gain += effect * share;
        }
    }

    /// Хороший концерт помнят дольше: радость сверх полной не пропадает, а проходит в следующие дни.
    fn keep_afterglow(&mut self, bot: usize, gains: &mut Effects, was_at_show: bool) {
        let pleasure = Need::Pleasure as usize;
        let decay = self.config.needs.pleasure.decay;
        let joy = self.bots.satisfaction[pleasure][bot] - decay + gains[pleasure];
        let afterglow = &mut self.bots.afterglow[bot];
        if was_at_show {
            *afterglow += (joy - 1.0).max(0.0);
        } else {
            let recalled = (1.0 - joy).clamp(0.0, *afterglow);
            *afterglow -= recalled;
            gains[pleasure] += recalled;
        }
    }

    /// Удовлетворённость убывает каждый день и растёт от всего, чем бот сегодня пользовался.
    fn satisfy(&mut self, bot: usize, gains: &Effects, decay: &Effects) {
        let needs = self.bots.satisfaction.iter_mut().zip(decay).zip(gains);
        for ((satisfaction, decay), gain) in needs {
            let value = &mut satisfaction[bot];
            *value = (*value - decay + gain).clamp(0.0, 1.0);
        }
    }

    /// Насколько полезна боту единица товара: сумма по всем потребностям, которые он закрывает.
    pub(crate) fn benefit(&self, good: Good, bot: usize) -> f64 {
        let consumption = &self.config.consumption;
        let daily_norm = match good {
            Good::Food => consumption.food_per_day,
            Good::Clothes => consumption.wardrobe * consumption.clothes_wear,
            Good::Tools | Good::Trade => return 0.0,
            Good::Shows => 1.0,
            // Телефон служит долго, поэтому за день тратится малая его часть.
            Good::Phones => 1.0 / self.config.phones.lifetime,
            Good::Housing | Good::Furniture | Good::Medicine | Good::Lessons => {
                return self.money_benefit(good, bot, 1.0);
            }
        };
        let effects = self.effects(good, bot);
        let used = Need::ALL.into_iter().filter(|&need| effects[need as usize] > 0.0);
        used.map(|need| self.priority(need, bot) * effects[need as usize] / daily_norm).sum()
    }

    /// Есть ли в мире товар, который закрывает потребность.
    pub(crate) fn can_be_satisfied(&self, need: Need) -> bool {
        match need {
            Need::Food | Need::Clothes => true,
            Need::Housing => self.is_available(Good::Housing),
            Need::Health => self.is_available(Good::Medicine),
            Need::Comfort => self.is_available(Good::Furniture),
            Need::Connection | Need::Status => self.is_available(Good::Phones),
            Need::Development => self.is_available(Good::Lessons),
            Need::Pleasure => self.is_available(Good::Shows) || self.is_available(Good::Phones),
        }
    }

    /// Вес потребности для этого бота сегодня.
    pub(crate) fn taste(&self, need: Need, bot: usize) -> f64 {
        self.config.needs.preference(need) * self.bots.desire[need as usize][bot]
    }

    /// Насколько потребность важна боту сейчас. Незакрытые нижние потребности ослабляют верхние,
    /// а сильный голод перебивает всё.
    pub(crate) fn priority(&self, need: Need, bot: usize) -> f64 {
        let needs = &self.config.needs;
        let priority = self.taste(need, bot) * (1.0 - self.after_decay(need, bot));
        // Чего бот не хочет, того не захочет и при закрытых нижних потребностях: их можно не считать.
        if need == Need::Food || priority == 0.0 {
            return priority;
        }
        // Пока телефонов нет, тоска по связи никому не мешает веселиться.
        let lower = Need::ALL[..need as usize].iter().copied().filter(|&need| self.can_be_satisfied(need));
        let (count, open) = self.open_needs(lower, bot);
        let gate = 1.0 - needs.order * open / count;
        priority * gate * self.satiety(bot)
    }

    /// Товар нужен на завтра, поэтому считаем, что сегодняшний спад уже случился.
    fn after_decay(&self, need: Need, bot: usize) -> f64 {
        let decay = self.config.needs.decay(need);
        (self.bots.satisfaction[need as usize][bot] - decay).clamp(0.0, 1.0)
    }

    /// Сколько потребностей в списке и насколько они не закрыты вместе.
    fn open_needs(&self, needs: impl Iterator<Item = Need>, bot: usize) -> (f64, f64) {
        let threshold = self.config.needs.threshold;
        needs.fold((0.0, 0.0), |(count, open), need| {
            (count + 1.0, open + 1.0 - (self.after_decay(need, bot) / threshold).min(1.0))
        })
    }

    fn openness(&self, needs: impl Iterator<Item = Need>, bot: usize) -> f64 {
        let (count, open) = self.open_needs(needs, bot);
        open / count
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

    fn decays(world: &World) -> Effects {
        Need::ALL.map(|need| world.config.needs.decay(need))
    }
    use crate::Goods;
    use crate::config::default_config;
    use crate::goods::UNIT;
    use crate::goods::basics;

    fn world(money: i64, food: Qty) -> World {
        let mut config = default_config();
        config.initial_money.mean = money;
        config.initial_money.deviation = 0;
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(world.bots.len(), basics(food, 0, 0));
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
        world.goods = Goods::new(world.bots.len(), basics(0, 20 * UNIT, 0));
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
        world.enjoy(0, &mut gains, Good::Food, 0.2);
        world.enjoy(0, &mut gains, Good::Food, 0.4);
        world.enjoy(0, &mut gains, Good::Clothes, 1.0);
        world.enjoy(0, &mut gains, Good::Tools, 1.0);
        world.satisfy(0, &gains, &decays(&world));
        let needs = &world.config.needs;
        let mut expected = Need::ALL.map(|need| 0.5 - needs.decay(need));
        expected[Need::Food as usize] += 0.6 * needs.food.effect;
        expected[Need::Clothes as usize] += needs.clothes.effect;
        for need in Need::ALL {
            assert!((world.bots.satisfaction[need as usize][0] - expected[need as usize]).abs() < 1e-12);
        }
    }

    /// Бот 0 – артист, остальные – зрители с одинаковыми деньгами и вчерашней радостью `pleasure`.
    fn hall(pleasure: f64) -> World {
        let mut world = world(100_000, 3 * UNIT);
        world.day = 1;
        world.bots.profession[0] = Good::Shows;
        world.bots.talent[Good::Shows as usize][0] = 1.0;
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.satisfaction[Need::Pleasure as usize].fill(pleasure);
        world
    }

    #[test]
    fn empty_seats_do_not_pile_up() {
        let mut world = hall(1.0);
        for _ in 0..3 {
            world.goods.start_day();
            world.produce().unwrap();
            assert_eq!(world.goods.shop(Good::Shows, 0), 20 * UNIT);
            world.trade().unwrap();
            world.close_services().unwrap();
            world.goods.verify().unwrap();
            assert_eq!(world.goods.shop(Good::Shows, 0), 0);
            assert_eq!(world.goods.flows(Good::Shows).lost, 20 * UNIT, "все веселы, никто не пришёл");
        }
    }

    /// Мест двадцать, а желающих тысяча: билет закрывает удовольствие в день покупки.
    #[test]
    fn show_is_enjoyed_the_same_day() {
        let mut world = hall(0.2);
        world.goods.start_day();
        world.produce().unwrap();
        world.trade().unwrap();
        world.consume().unwrap();
        world.goods.verify().unwrap();
        assert_eq!(world.goods.flows(Good::Shows).consumed, 20 * UNIT);
        let pleased =
            world.bots.satisfaction[Need::Pleasure as usize].iter().filter(|&&joy| joy > 0.5).count();
        assert_eq!(pleased, 20);
        assert_eq!(world.bots.satisfaction[Need::Food as usize][1], 1.0);
    }

    #[test]
    fn joy_lasts_about_a_week_and_hungry_bots_stay_home() {
        let mut world = hall(0.2);
        let mut visits = Vec::new();
        for day in 1..=30 {
            let ticket = world.wanted(Good::Shows, 1);
            if ticket > 0 {
                visits.push(day);
            }
            let mut gains = Effects::default();
            world.enjoy(0, &mut gains, Good::Shows, to_units(ticket));
            gains[Need::Food as usize] = 1.0;
            world.satisfy(1, &gains, &decays(&world));
        }
        // Первый поход ещё зависит от стартового настроения.
        assert!(visits[1..].windows(2).all(|days| days[1] - days[0] == 7), "{visits:?}");

        let mut world = hall(0.0);
        assert_eq!(world.wanted(Good::Shows, 1), UNIT);
        world.bots.satisfaction[Need::Food as usize][1] = 0.5;
        assert_eq!(world.wanted(Good::Shows, 1), 0);
        world.bots.satisfaction[Need::Food as usize][1] = 1.0;
        world.config.switches.entertainment = false;
        assert_eq!(world.wanted(Good::Shows, 1), 0);
    }

    /// Радость от билета качества 4 вдвое больше и проходит вдвое дольше: через две недели, а не через одну.
    #[test]
    fn good_concert_is_remembered_longer() {
        let days_until_next = |quality: f64| {
            let mut world = hall(0.4);
            world.goods.produce_quality(Good::Shows, 0, UNIT, quality).unwrap();
            world.goods.hand_over(Good::Shows, 0, 1, UNIT).unwrap();
            for bot in 0..world.bots.len() {
                world.goods.forage(Good::Food, bot, 40 * UNIT).unwrap();
            }
            (1..30).find(|_| {
                world.consume().unwrap();
                world.wanted(Good::Shows, 1) > 0
            })
        };
        assert_eq!([days_until_next(1.0), days_until_next(4.0)], [Some(7), Some(14)]);
    }

    /// Гардероб вчетверо лучшего качества одевает вдвое лучше.
    #[test]
    fn better_clothes_satisfy_more() {
        let gain = |quality: f64| {
            let mut world = world(0, 0);
            world.goods.produce_quality(Good::Clothes, 0, 10 * UNIT, quality).unwrap();
            world.goods.hand_over(Good::Clothes, 0, 0, 10 * UNIT).unwrap();
            let mut gains = Effects::default();
            world.enjoy(0, &mut gains, Good::Clothes, 0.1);
            gains[Need::Clothes as usize]
        };
        assert!((gain(4.0) / gain(1.0) - 2.0).abs() < 1e-12);
    }
}
