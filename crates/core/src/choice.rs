//! Что стоит покупать, когда вещи бывают простыми и дорогими (раздел 4 описания, «Качество и выбор»).
//!
//! Покупатель переводит пользу в деньги: сколько вещь для него стоит при его кошельке. Из предложений он берёт то,
//! где эта сумма сильнее всего превышает цену. Все суммы пропорциональны деньгам бота, поэтому, если умножить
//! и деньги, и цены на одно число, выбор не изменится.

use crate::goods::{Qty, UNIT, to_qty, to_units};
use crate::market::Fair;
use crate::math::pow;
use crate::needs::Need;
use crate::rng::{Purpose, Rng};
use crate::{Good, SimError, World};

/// С какой точностью ищется число вещей, которое стоит держать.
const COUNT_PRECISION: f64 = 1e-3;

/// На что бот смотрит у прилавка.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shopper {
    pub bot: usize,
    /// Сколько он может откладывать в день.
    pub pace: f64,
    /// Дороже этого не купить, даже если копить.
    pub limit: f64,
    /// Качество, на которое он уже копит, 0 – не копит.
    pub target: f64,
}

impl Shopper {
    /// Когда нужна только ценность вещи, а не то, по карману ли она.
    pub fn plain(bot: usize) -> Self {
        Self { bot, pace: 0.0, limit: f64::INFINITY, target: 0.0 }
    }
}

/// Всё, что нужно знать о боте, чтобы оценить любое предложение товара. Считается один раз на весь прилавок.
pub(crate) struct Appetite {
    bot: usize,
    worth: Worth,
    /// Новой вещи нет места.
    is_crowded: bool,
    /// Заметно хуже этого бот не возьмёт: на такое качество он копит.
    target: f64,
    /// Заменить целый телефон или вещь из полного гардероба может только вещь не хуже этой.
    lowest: f64,
    noticeable: f64,
}

/// Как ценность вещи зависит от качества.
enum Worth {
    /// Не зависит.
    Same(f64),
    /// Растёт вместе с пользой.
    Useful(f64),
    /// Гардероб или мебель.
    Things {
        empty_place: f64,
        scarcity: f64,
        own_quality: f64,
        renewal: Option<f64>,
    },
    Phone(f64),
}

impl Appetite {
    /// Кто копит на хорошую вещь, не разменивается на заметно худшую. Целый телефон и вещь из полного гардероба
    /// меняют только на заметно лучшие. Мебель, для которой в обветшавшем доме уже нет места, не берут совсем.
    pub fn accepts(&self, quality: f64) -> bool {
        !self.is_crowded && quality * self.noticeable > self.target && quality >= self.lowest
    }
}

/// Что он выбрал.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Choice {
    pub price: f64,
    /// Во сколько боту обойдётся дорога за вещью.
    pub toll: f64,
    pub quality: f64,
    /// Своя вещь не хуже чужих: её он и возьмёт.
    pub own: bool,
}

impl World {
    /// Действует ли для товара выбор по качеству.
    pub(crate) fn is_judged_by_quality(&self, good: Good) -> bool {
        self.config.switches.quality && good.has_quality()
    }

    /// Сколько пользы в вещи по сравнению с простой.
    pub(crate) fn usefulness(quality: f64) -> f64 {
        quality.sqrt()
    }

    /// Во сколько денег бот ценит единицу товара. Чем больше у него денег, тем дешевле для него монета.
    pub(crate) fn worth(&self, good: Good, shopper: &Shopper, quality: f64) -> f64 {
        self.worth_of(&self.appetite(good, shopper), quality)
    }

    pub(crate) fn worth_of(&self, appetite: &Appetite, quality: f64) -> f64 {
        match appetite.worth {
            Worth::Same(worth) => worth,
            Worth::Useful(scale) => scale * Self::usefulness(quality),
            Worth::Phone(scale) => scale * self.phone_gain(appetite.bot, quality),
            Worth::Things { empty_place, scarcity, own_quality, renewal } => {
                let useful = Self::usefulness(quality);
                let to_empty_place = empty_place * useful * scarcity;
                match renewal.filter(|_| quality > own_quality) {
                    // Место займёт вещь не хуже прежних, а сверх того весь гардероб станет лучше.
                    Some(renewal) => {
                        let own = Self::usefulness(own_quality);
                        to_empty_place * own / useful + renewal * (useful - own) * scarcity
                    }
                    None => to_empty_place,
                }
            }
        }
    }

    pub(crate) fn appetite(&self, good: Good, shopper: &Shopper) -> Appetite {
        let bot = shopper.bot;
        let noticeable = self.config.quality.noticeable;
        let own = self.goods.own(good, bot);
        let has_phone = good == Good::Phones && own >= UNIT;
        let is_full = good.is_collected()
            && self.config.switches.renewal
            && self.places(good, bot) - to_units(own) < 1.0;
        let is_replacing = has_phone || is_full;
        Appetite {
            bot,
            worth: self.how_worth_grows(good, shopper),
            is_crowded: good == Good::Furniture && own > to_qty(self.places(good, bot)),
            target: shopper.target,
            lowest: if is_replacing { noticeable * self.goods.own_quality(good, bot) } else { 0.0 },
            noticeable,
        }
    }

    fn how_worth_grows(&self, good: Good, shopper: &Shopper) -> Worth {
        let (config, bot) = (&self.config.quality, shopper.bot);
        let money = self.money(bot) as f64;
        match good {
            Good::Clothes | Good::Furniture => {
                // Каждая следующая вещь в гардеробе нужна меньше предыдущей.
                let full = to_units(self.goods.own(good, bot)) / self.places(good, bot);
                let (thing_worth, preference) = self.taste_for(good, bot);
                let want = preference * (1.0 - full).max(0.0) * self.satiety(bot);
                Worth::Things {
                    empty_place: thing_worth * money * want,
                    scarcity: self.scarcity(good, bot),
                    own_quality: self.goods.own_quality(good, bot),
                    renewal: self.renewal_scale(good, bot),
                }
            }
            Good::Shows => Worth::Useful(config.show_worth * money * self.priority(Need::Pleasure, bot)),
            Good::Phones => {
                let patience = self.config.market.max_saving_days / self.config.phones.full_want;
                Worth::Phone(shopper.pace * patience)
            }
            Good::Housing => {
                let housing = &self.config.housing;
                let want = self.taste(Need::Housing, bot) * self.satiety(bot);
                Worth::Same(housing.worth * money * want / self.home_size(bot).max(to_units(1)))
            }
            Good::Medicine => Worth::Same(self.medicine_worth(shopper)),
            Good::Lessons => Worth::Same(self.lesson_worth(shopper)),
            Good::Food | Good::Tools | Good::Trade => Worth::Same(0.0),
        }
    }

    /// Сколько таких вещей помещается у бота: в гардеробе или в доме.
    pub(crate) fn places(&self, good: Good, bot: usize) -> f64 {
        match good {
            Good::Furniture => self.furniture_places(bot),
            _ => self.config.consumption.wardrobe,
        }
    }

    /// Сколько мест ещё пустует.
    pub(crate) fn room_for(&self, good: Good, bot: usize) -> f64 {
        (self.places(good, bot) - to_units(self.goods.own(good, bot))).max(0.0)
    }

    /// Какую долю денег бот отдаст за простую вещь на пустое место и насколько важна сама потребность.
    fn taste_for(&self, good: Good, bot: usize) -> (f64, f64) {
        match good {
            Good::Furniture => (self.config.furniture.worth, self.taste(Need::Comfort, bot)),
            _ => (self.config.quality.clothes_worth, self.taste(Need::Clothes, bot)),
        }
    }

    /// Во сколько раз следующая вещь нужна меньше, если их уже больше, чем мест в обычном доме (`furniture_plenty`).
    /// При степени 1 мерка та же, что у дома: вдвое больше вещей – вдвое меньше нужна прибавка.
    fn scarcity(&self, good: Good, bot: usize) -> f64 {
        self.scarcity_at(good, to_units(self.goods.own(good, bot)))
    }

    /// То же, если бы вещей было `count`.
    fn scarcity_at(&self, good: Good, count: f64) -> f64 {
        let enough = self.config.furniture.places;
        if good != Good::Furniture || !self.config.switches.furniture_plenty || count <= enough {
            return 1.0;
        }
        self.plenty(enough / count)
    }

    fn plenty(&self, share: f64) -> f64 {
        let power = self.config.furniture.plenty_power;
        // Обычно это 1 или 2, а степень считать долго.
        if power == 1.0 {
            share
        } else if power == 2.0 {
            share * share
        } else {
            pow(share, power)
        }
    }

    /// Сколько всего вещей стоит держать по такой цене. Без насыщения следующая, `n`-я, стоила бы для бота
    /// `empty * (1 - n / places) + better`, а сверх обычного дома это ещё умножается на `(enough / n) ^ plenty_power`.
    fn worthwhile_count(&self, places: f64, empty: f64, better: f64, price: f64) -> f64 {
        let enough = self.config.furniture.places;
        let plain = places * (1.0 - (price - better) / empty);
        if plain <= enough {
            return plain;
        }
        if self.config.furniture.plenty_power == 1.0 {
            return (enough * (empty + better) / (price + empty * enough / places)).max(enough);
        }
        let is_worth =
            |count: f64| (empty * (1.0 - count / places) + better) * self.plenty(enough / count) > price;
        let (mut low, mut high) = (enough, plain.min(places));
        if is_worth(high) {
            return high;
        }
        // Ценность убывает с каждой вещью, поэтому место, где она сравняется с ценой, ищем делением пополам.
        while high - low > COUNT_PRECISION {
            let count = (low + high) / 2.0;
            if is_worth(count) { low = count } else { high = count }
        }
        low
    }

    /// Сколько стоит для бота замена одной вещи гардероба или мебели на лучшую. `None` – она не лучше
    /// или правило выключено.
    ///
    /// Польза гардероба из `n` вещей складывается из убывающей пользы каждой, `1 - n / wardrobe`, поэтому
    /// средняя вещь в нём стоит `1 - full / 2` от первой. Замена меняет только её качество.
    fn improvement_worth(&self, good: Good, bot: usize, quality: f64) -> Option<f64> {
        let own = self.goods.own_quality(good, bot);
        if quality <= own {
            return None;
        }
        let gap = Self::usefulness(quality) - Self::usefulness(own);
        Some(self.renewal_scale(good, bot)? * gap * self.scarcity(good, bot))
    }

    /// То же на единицу пользы, без поправки на избыток вещей. `None` – менять нечего или правило выключено.
    fn renewal_scale(&self, good: Good, bot: usize) -> Option<f64> {
        if !self.config.switches.renewal || self.goods.own(good, bot) == 0 {
            return None;
        }
        let full = (to_units(self.goods.own(good, bot)) / self.places(good, bot)).min(1.0);
        let (thing_worth, preference) = self.taste_for(good, bot);
        let scale = thing_worth * self.money(bot) as f64 * preference * self.satiety(bot);
        Some(scale * (1.0 - full / 2.0))
    }

    /// Сколько вещей гардероба стоит сменить на такие: пока разница с оставшимися заметна и стоит своей цены.
    /// Выбрасывается вещь среднего качества: отдельных вещей модель не помнит.
    fn worth_renewing(&self, good: Good, bot: usize, quality: f64, price: f64) -> f64 {
        let own = self.goods.own_quality(good, bot);
        match self.improvement_worth(good, bot, quality) {
            Some(better) if quality >= self.config.quality.noticeable * own && better > price => {
                let gap = Self::usefulness(quality) - Self::usefulness(own);
                // До такого среднего качества гардероба следующая замена ещё окупается.
                let worthwhile = Self::usefulness(quality) - gap * price / better;
                let target = (worthwhile * worthwhile).min(quality / self.config.quality.noticeable);
                to_units(self.goods.own(good, bot)) * (target - own) / (quality - own)
            }
            _ => 0.0,
        }
    }

    /// Стоит ли заглянуть к портным или столярам, когда всё место занято. Если дом обветшал и мебели больше,
    /// чем мест, новой не покупают.
    pub(crate) fn may_renew(&self, good: Good, bot: usize) -> bool {
        good.is_collected()
            && self.config.switches.renewal
            && self.is_judged_by_quality(good)
            && (good == Good::Clothes || self.goods.own(good, bot) <= to_qty(self.places(good, bot)))
    }

    /// Освобождает место для `qty` купленных вещей: из полного гардероба выбрасывается столько же старых.
    pub(crate) fn discard_old_things(&mut self, good: Good, bot: usize, qty: Qty) -> Result<(), SimError> {
        if self.may_renew(good, bot) {
            let own = self.goods.own(good, bot);
            let extra = own + qty - to_qty(self.places(good, bot));
            self.goods.discard(good, bot, extra.clamp(0, own))?;
        }
        Ok(())
    }

    /// Сколько пользы в день прибавит новый телефон. Кто меняет целый, тот теряет остаток старого.
    pub(crate) fn phone_gain(&self, bot: usize, quality: f64) -> f64 {
        let kept = if self.goods.own(Good::Phones, bot) < UNIT {
            0.0
        } else {
            let left = f64::from(self.bots.phone_left[bot]) / self.config.phones.lifetime;
            self.phone_benefit(bot, self.goods.own_quality(Good::Phones, bot)) * left.min(1.0)
        };
        self.phone_benefit(bot, quality) - kept
    }

    /// Сколько вещей по такой цене ещё стоит взять: пока польза следующей больше цены.
    pub(crate) fn worth_taking(&self, good: Good, shopper: &Shopper, quality: f64, price: f64) -> Qty {
        let appetite = self.appetite(good, shopper);
        let worth = self.worth_of(&appetite, quality);
        if worth <= price || !appetite.accepts(quality) {
            return 0;
        }
        match good {
            Good::Clothes | Good::Furniture => {
                let left = self.room_for(good, shopper.bot);
                if good == Good::Furniture && self.config.switches.furniture_plenty {
                    return self.furniture_worth_taking(shopper.bot, quality, price, worth, left);
                }
                match self.improvement_worth(good, shopper.bot, quality) {
                    // Лучшей вещью стоит занять все пустые места, а потом менять и старые.
                    Some(better) if better >= price => {
                        let renewed = self.worth_renewing(good, shopper.bot, quality, price);
                        (left + renewed) as Qty * UNIT
                    }
                    // Пустым местам остаётся оправдать только ту часть цены, которую не оправдало качество.
                    Some(better) => (left * (1.0 - (price - better) / (worth - better))).ceil() as Qty * UNIT,
                    None => (left * (1.0 - price / worth)).ceil() as Qty * UNIT,
                }
            }
            // Дом достраивают до размера, при котором следующая единица стоит ровно свою цену.
            Good::Housing => {
                let size = self.home_size(shopper.bot);
                to_qty(size.max(to_units(1)) * worth / price - size)
            }
            Good::Lessons => to_qty(self.lesson_left(shopper.bot)),
            Good::Medicine => to_qty(self.medicine_worth_taking(shopper.bot, worth, price)),
            _ => UNIT,
        }
    }

    /// Мебель, которой может стать много: каждая следующая сверх обычного дома нужна меньше прошлой.
    fn furniture_worth_taking(&self, bot: usize, quality: f64, price: f64, worth: f64, left: f64) -> Qty {
        let good = Good::Furniture;
        let (own, places) = (to_units(self.goods.own(good, bot)), self.places(good, bot));
        let scarcity = self.scarcity(good, bot);
        let better = self.improvement_worth(good, bot, quality).unwrap_or(0.0) / scarcity;
        if left > 0.0 {
            // Ценность первой вещи в пустом доме: из неё выводится ценность любой следующей.
            let empty = (worth / scarcity - better) * places / left;
            let more = self.worthwhile_count(places, empty, better, price) - own;
            if more < left {
                return more.max(0.0).ceil() as Qty * UNIT;
            }
        }
        // Дом будет полон. Старое меняют, только если это стоит своей цены и при полном доме.
        let when_full = self.scarcity_at(good, places.max(own)) / scarcity;
        let renewed = self.worth_renewing(good, bot, quality, price / when_full);
        (left + renewed) as Qty * UNIT
    }

    /// Стоит ли бот перед витриной ради замены целого телефона. Присматривается он раз в месяц,
    /// а решив копить – каждый день.
    pub(crate) fn may_replace_phone(&self, bot: usize) -> bool {
        self.is_judged_by_quality(Good::Phones)
            && self.is_ready_for_phone(bot)
            && self.goods.own(Good::Phones, bot) >= UNIT
            && (self.is_review_day(bot) || self.bots.need_savings[bot].goal == Some(Good::Phones))
    }

    /// Во сколько мастер ценит свою вещь, когда берёт её себе: по рынку с поправкой на качество, но не дороже,
    /// чем просит сам.
    pub(crate) fn own_price(&self, good: Good, bot: usize) -> f64 {
        let quality = self.goods.shop_quality(good, bot);
        self.fair_price_in(good, self.village(bot), quality).min(self.price(good, bot))
    }

    /// Выбирает из увиденного самое выгодное, лучшие предложения ставит первыми, невыгодные убирает.
    pub(crate) fn choose(&self, good: Good, shopper: &Shopper, fair: &mut Fair) -> Option<Choice> {
        let bot = shopper.bot;
        if fair.offers_mut(good).is_empty() && !self.has_goods(good, bot) {
            return None;
        }
        let appetite = self.appetite(good, shopper);
        let surplus = |quality: f64, price: f64, toll: f64| {
            // Считать пользу дорого, а большинство предложений отпадает и без этого.
            if price > shopper.limit || !appetite.accepts(quality) {
                return None;
            }
            let surplus = self.worth_of(&appetite, quality) - price - toll;
            (surplus > 0.0).then_some(surplus)
        };
        let mut ranked = std::mem::take(&mut fair.ranked);
        ranked.clear();
        let offers = fair.offers_mut(good);
        ranked.extend(offers.iter().filter_map(|&seller| {
            let toll = self.toll(good, bot, self.road(good, bot, seller));
            let quality = self.goods.shop_quality(good, seller);
            Some((seller, surplus(quality, self.price(good, seller), toll)?))
        }));
        ranked.sort_by(|a, b| b.1.total_cmp(&a.1));
        offers.clear();
        offers.extend(ranked.iter().map(|&(seller, _)| seller));
        let best = ranked.first().map(|&(seller, surplus)| {
            let choice = Choice {
                price: self.price(good, seller),
                toll: self.toll(good, bot, self.road(good, bot, seller)),
                quality: self.goods.shop_quality(good, seller),
                own: false,
            };
            (choice, surplus)
        });
        fair.ranked = ranked;
        let own = self.has_goods(good, bot).then(|| Choice {
            price: self.own_price(good, bot),
            toll: 0.0,
            quality: self.goods.shop_quality(good, bot),
            own: true,
        });
        let own = own.and_then(|choice| Some((choice, surplus(choice.quality, choice.price, 0.0)?)));
        match (own, best) {
            (Some(own), Some(best)) => Some(if own.1 >= best.1 { own.0 } else { best.0 }),
            (own, best) => own.or(best).map(|(choice, _)| choice),
        }
    }
}

/// Концерты: о них знают заранее.
impl World {
    /// Слышал ли бот об артисте. Охват – это и есть доля тех, кто о нём слышал; круг у каждого артиста свой
    /// и растёт вместе с охватом.
    pub(crate) fn knows_artist(&self, bot: usize, artist: usize) -> bool {
        let known =
            if self.config.switches.reach { self.bots.reach[artist] } else { self.config.reach.start };
        let seed = u64::from(self.config.seed);
        let place = Rng::new(seed, artist as u32, bot as u32, Purpose::Fans).uniform();
        bot != artist && place * self.bots.len() as f64 <= known
    }

    /// Без качества выступления различаются только ценой.
    pub(crate) fn cheapest_show(&self, bot: usize, fair: &mut Fair) -> Option<Choice> {
        let good = Good::Shows;
        let full_price = |seller: usize| self.full_price(good, bot, seller, 1.0);
        fair.offers_mut(good).sort_by(|&a, &b| full_price(a).total_cmp(&full_price(b)));
        if self.has_goods(good, bot) {
            return Some(Choice { price: self.local_price(good, bot), toll: 0.0, quality: 1.0, own: true });
        }
        let &seller = fair.offers_mut(good).first()?;
        let toll = self.toll(good, bot, self.road(good, bot, seller));
        Some(Choice { price: self.price(good, seller), toll, quality: 1.0, own: false })
    }

    /// Добавляет к увиденным афишам сегодняшние концерты известных боту артистов.
    pub(crate) fn add_known_concerts(&self, bot: usize, fair: &mut Fair) {
        for i in 0..fair.concerts.len() {
            let (artist, wait) = fair.concerts[i];
            if wait == 0
                && self.has_goods(Good::Shows, artist)
                && self.can_attend(bot, artist)
                && !fair.offers_mut(Good::Shows).contains(&artist)
                && self.knows_artist(bot, artist)
            {
                fair.offers_mut(Good::Shows).push(artist);
            }
        }
    }

    /// Торговец в чужом селе ходит только на тамошние концерты.
    fn can_attend(&self, bot: usize, artist: usize) -> bool {
        !self.buys_on_the_spot(bot) || self.village(bot) == self.village(artist)
    }

    /// Стоит ли подождать концерта вместо сегодняшнего выбора. Каждый день без радости – потеря: из простого
    /// выступления за день проходит `decay / effect` его пользы.
    pub(crate) fn waits_for_concert(&self, shopper: &Shopper, today: Option<Choice>, fair: &Fair) -> bool {
        let worth = |quality: f64| {
            if self.config.switches.quality {
                self.worth(Good::Shows, shopper, quality)
            } else {
                // Без качества все выступления одинаковы, важна только цена.
                shopper.limit
            }
        };
        let pleasure = &self.config.needs.pleasure;
        let day_lost = worth(1.0) * pleasure.decay / pleasure.effect;
        let now = today.map_or(0.0, |choice| worth(choice.quality) - choice.price - choice.toll);
        fair.concerts.iter().any(|&(artist, wait)| {
            let (quality, price) = (self.bots.quality[artist], self.next_price(artist));
            let toll = self.toll(Good::Shows, shopper.bot, self.road(Good::Shows, shopper.bot, artist));
            wait > 0
                && price <= shopper.limit
                && worth(quality) - price - toll - day_lost * f64::from(wait) > now
                && self.can_attend(shopper.bot, artist)
                && self.knows_artist(shopper.bot, artist)
        })
    }

    /// Сколько будет стоить билет на следующее выступление: качество с прошлого раза могло измениться.
    fn next_price(&self, artist: usize) -> f64 {
        self.price(Good::Shows, artist) * self.bots.quality[artist]
            / self.goods.shop_quality(Good::Shows, artist)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::basics;
    use crate::needs::Need;
    use crate::{DAYS_PER_YEAR, Goods, Money};

    const BUYER: usize = 0;
    const SIMPLE: usize = 1;
    const FINE: usize = 2;

    /// Покупатель и два мастера: у одного вещи простые, у другого вчетверо лучше и вчетверо дороже.
    fn counter(good: Good, money: Money, price: f64) -> World {
        let mut config = default_config();
        config.population = 3;
        (config.initial_money.mean, config.initial_money.deviation) = (money, 0);
        let mut world = World::new(config).unwrap();
        world.day = 750;
        world.goods = Goods::new(3, basics(3 * UNIT, 0, 0));
        // Обычный дом, чтобы было куда поставить мебель.
        world.goods.produce(Good::Housing, BUYER, 360 * UNIT).unwrap();
        world.goods.hand_over(Good::Housing, BUYER, BUYER, 360 * UNIT).unwrap();
        world.bots.profession = vec![Good::Food, good, good];
        for (seller, quality) in [(SIMPLE, 1.0), (FINE, 4.0)] {
            world.goods.produce_quality(good, seller, 50 * UNIT, quality).unwrap();
            world.bots.price[good as usize][seller] = price * quality;
        }
        world.market_price[good as usize] = price;
        world.bots.review_day.fill(0);
        world.bots.phone_known.fill(true);
        world.bots.phone_ready.fill(true);
        world.bots.ambition.fill(0.5);
        world.bots.envy.fill(0.5);
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.satisfaction[Need::Pleasure as usize].fill(0.0);
        world
    }

    /// День на рынке. Возвращает качество купленного.
    fn visit(world: &mut World) -> Option<f64> {
        world.purchases.clear();
        let mut fair = world.open_fair();
        let mut rng = world.rng(BUYER, Purpose::Offers);
        world.go_shopping(BUYER, &mut fair, &mut rng).unwrap();
        world.goods.verify().unwrap();
        world.ledger.verify().unwrap();
        world.purchases.iter().find(|purchase| purchase.good.has_quality()).map(|purchase| purchase.quality)
    }

    /// Прямого правила «богатый берёт дорогое» нет: разница только в том, сколько значит для бота монета.
    #[test]
    fn poor_and_rich_choose_differently_at_the_same_counter() {
        let goods = [
            (Good::Clothes, 1000.0),
            (Good::Shows, 500.0),
            (Good::Phones, 10_000.0),
            (Good::Furniture, 3000.0),
        ];
        for (good, price) in goods {
            let bought = |money| visit(&mut counter(good, money, price));
            let first = |money| {
                (0..4 * i64::pow(10, 7)).step_by(money).find_map(|money| Some((money, bought(money)?)))
            };
            let (poor, simple) = first(5000).unwrap();
            assert_eq!(simple, 1.0, "{good:?}: первым по карману становится простое");
            assert_eq!(bought(poor * 100), Some(4.0), "{good:?}");
            assert_eq!(bought(poor / 3), None, "{good:?}: не стоит своих денег");
        }
    }

    /// Цены за 10 лет падают в 18 раз. Если бы ценность монеты не менялась вместе с ними, все разлюбили бы простое.
    #[test]
    fn choices_do_not_depend_on_the_price_level() {
        let mut config = default_config();
        config.seed = 5;
        let mut world = World::new(config).unwrap();
        for _ in 0..4 * DAYS_PER_YEAR {
            world.step().unwrap();
        }
        let scaled = |factor: i64| {
            let mut world = world.clone();
            for bot in 0..world.bots.len() {
                let extra = world.money(bot) * (factor - 1);
                world.ledger.issue(world.bots.accounts[bot], extra).unwrap();
                for savings in [&mut world.bots.need_savings[bot], &mut world.bots.tool_savings[bot]] {
                    savings.amount *= factor;
                    savings.price *= factor as f64;
                }
            }
            let prices = world.bots.price.iter_mut().flatten().chain(&mut world.market_price);
            prices.for_each(|price| *price *= factor as f64);
            world
                .bots
                .income
                .iter_mut()
                .chain(&mut world.bots.essential_spending)
                .for_each(|income| *income *= factor as f64);
            world.day += 1;
            // Время строителей и места в залах к утру новые.
            world.goods.start_day();
            world.review_desires();
            world.fall_ill();
            world.produce().unwrap();
            world.trade().unwrap();
            let chosen = |good: Good| good.has_quality() || good.is_hired();
            let bought = world.purchases.iter().filter(|purchase| chosen(purchase.good));
            bought.map(|p| (p.good, p.buyer, p.seller, p.qty)).collect::<Vec<_>>()
        };
        // Сначала в тысячу раз, чтобы округление до монеты ничего не решало.
        let base = scaled(1000);
        for good in
            [Good::Clothes, Good::Shows, Good::Housing, Good::Furniture, Good::Medicine, Good::Lessons]
        {
            let count = base.iter().filter(|purchase| purchase.0 == good).count();
            assert!(count > 3, "{good:?}: {count}");
        }
        let other = scaled(10_000);
        assert_eq!(other.len(), base.len());
        for (a, b) in other.iter().zip(&base) {
            assert_eq!((a.0, a.1, a.2), (b.0, b.1, b.2));
            // Чужое время делится до тысячных: последнюю из них решает округление денег.
            assert!((a.3 - b.3).abs() <= Qty::from(a.0.is_hired()), "{a:?} и {b:?}");
        }
    }

    /// Богач с полным гардеробом простых вещей меняет их на лучшие, а простых больше не берёт. Денег и вещей
    /// при этом не появляется и не пропадает: `visit` сверяет обе книги.
    #[test]
    fn full_wardrobe_is_renewed_with_noticeably_better_clothes() {
        let after = |rule: bool, fine: f64| {
            let mut world = counter(Good::Clothes, 10_000_000, 1000.0);
            world.config.switches.renewal = rule;
            let mut better = Goods::new(3, basics(3 * UNIT, 0, 0));
            better.produce_quality(Good::Clothes, SIMPLE, 100 * UNIT, 1.0).unwrap();
            better.hand_over(Good::Clothes, SIMPLE, BUYER, 100 * UNIT).unwrap();
            better.produce_quality(Good::Clothes, FINE, 50 * UNIT, fine).unwrap();
            world.goods = better;
            world.bots.price[Good::Clothes as usize][FINE] = 1000.0 * fine;
            let bought = visit(&mut world);
            let own = world.goods.own(Good::Clothes, BUYER);
            (bought, own, world.goods.own_quality(Good::Clothes, BUYER) > 1.0)
        };
        assert_eq!(after(true, 4.0), (Some(4.0), 100 * UNIT, true));
        assert_eq!(after(false, 4.0), (None, 100 * UNIT, false));
        assert_eq!(after(true, 1.4), (None, 100 * UNIT, false), "разница незаметна");
    }

    /// Меняют, пока следующая замена стоит своей цены: чем дороже вещь, тем меньше старых уходит.
    #[test]
    fn renewal_stops_when_the_next_swap_is_not_worth_its_price() {
        let mut world = counter(Good::Clothes, 10_000_000, 1000.0);
        world.goods = Goods::new(3, basics(3 * UNIT, 0, 0));
        world.goods.produce_quality(Good::Clothes, SIMPLE, 100 * UNIT, 1.0).unwrap();
        world.goods.hand_over(Good::Clothes, SIMPLE, BUYER, 100 * UNIT).unwrap();
        let swap = world.improvement_worth(Good::Clothes, BUYER, 4.0).unwrap();
        let renewed = |price: f64| world.worth_renewing(Good::Clothes, BUYER, 4.0, price);
        assert_eq!(renewed(swap), 0.0);
        assert!(renewed(swap * 0.9) > 0.0 && renewed(swap * 0.9) < renewed(swap * 0.5));
        // Почти даром – до тех пор, пока новое ещё заметно лучше: средний гардероб 4 / 1,5.
        assert!((renewed(1.0) - 100.0 * (4.0 / 1.5 - 1.0) / 3.0).abs() < 1e-9);
        // Половина прибавки оправдана, когда гардероб стал вполовину ближе к новому по пользе.
        assert!((renewed(swap * 0.5) - 100.0 * (1.5 * 1.5 - 1.0) / 3.0).abs() < 1e-9);
    }

    /// Лучшее ещё не по карману, но бот копит на него и простым не соблазняется.
    #[test]
    fn saving_for_a_fine_phone_ignores_simple_ones() {
        let mut world = counter(Good::Phones, 100_000, 5000.0);
        world.day = 750;
        assert_eq!(visit(&mut world), None);
        let goal = world.bots.need_savings[BUYER].clone();
        assert_eq!((goal.goal, goal.quality, goal.price), (Some(Good::Phones), 4.0, 20_000.0));
        // Хороших сегодня нет: бот всё равно копит дальше.
        let mut alone = world.clone();
        alone.goods.lose(Good::Phones, FINE, 50 * UNIT).unwrap();
        alone.day += 1;
        assert_eq!(visit(&mut alone), None);
        assert!(alone.bots.need_savings[BUYER].amount > goal.amount);
        let days = (1..29).find(|day| {
            world.day = 750 + day;
            visit(&mut world) == Some(4.0)
        });
        assert!(days.is_some());
        // Через месяц он пересмотрит цель и возьмёт простой, если хорошие так и не появились.
        alone.day = 780;
        alone.config.market.daily_share = 0.1;
        assert_eq!(visit(&mut alone), Some(1.0));
    }

    /// Целый телефон меняют только на заметно лучший. Старый выбрасывают, а знакомые узнают о новом вечером.
    #[test]
    fn working_phone_is_replaced_only_by_a_much_better_one() {
        let after = |own: f64, left: u32, money: Money| {
            let mut world = counter(Good::Phones, money, 1000.0);
            world.goods.produce_quality(Good::Phones, BUYER, UNIT, own).unwrap();
            world.goods.hand_over(Good::Phones, BUYER, BUYER, UNIT).unwrap();
            (world.bots.phone_left[BUYER], world.bots.phone_quality[BUYER]) = (left, own);
            (visit(&mut world), world)
        };
        let (bought, mut world) = after(1.0, 100, 10_000_000);
        assert_eq!(bought, Some(4.0));
        assert_eq!(world.goods.own(Good::Phones, BUYER), UNIT);
        assert_eq!(world.goods.flows(Good::Phones).discarded, UNIT);
        assert_eq!((world.bots.phone_left[BUYER], world.bots.phone_quality[BUYER]), (100, 1.0));
        world.use_phone(BUYER).unwrap();
        assert!(world.bots.phone_left[BUYER] > 100);
        assert_eq!(world.bots.phone_quality[BUYER], 4.0);

        assert_eq!(after(3.0, 100, 10_000_000).0, None, "разница незаметна");
        assert_eq!(after(1.0, 700, 20_000).0, None, "старый ещё хорош, а деньги не лишние");
        let mut other_day = after(3.0, 100, 10_000_000).1;
        other_day.day += 1;
        assert!(!other_day.may_replace_phone(BUYER), "присматривается раз в месяц");
    }

    /// Каждая следующая вещь нужна меньше: гардероб заполняют, пока это стоит своих денег.
    #[test]
    fn wardrobe_is_filled_while_it_is_worth_the_price() {
        let mut world = counter(Good::Clothes, 100_000, 3000.0);
        world.config.market.daily_share = 1.0;
        assert_eq!(visit(&mut world), Some(1.0));
        // Простая вещь стоит для бота 6% денег. Пока он выбирал, денег не убавилось.
        let expected: f64 = 100.0 * (1.0 - 3000.0 / (0.06 * 100_000.0));
        let bought = to_units(world.goods.own(Good::Clothes, BUYER));
        assert!(bought > 20.0 && bought <= expected.ceil(), "{bought} из {expected}");
    }

    /// Портной берёт своё, если оно не хуже чужого, а иначе покупает у других.
    #[test]
    fn tailor_wears_own_clothes_only_if_they_are_the_best_choice() {
        let own_left = |quality: f64| {
            let mut world = counter(Good::Clothes, 10_000_000, 1000.0);
            world.bots.profession[BUYER] = Good::Clothes;
            world.goods.produce_quality(Good::Clothes, BUYER, 5 * UNIT, quality).unwrap();
            world.bots.price[Good::Clothes as usize][BUYER] = 1000.0 * quality;
            visit(&mut world);
            world.goods.shop(Good::Clothes, BUYER)
        };
        assert_eq!(own_left(5.0), 0);
        assert_eq!(own_left(1.0), 5 * UNIT);
    }

    /// Артист даёт концерт через `wait` дней, сегодня выступает обычный.
    fn poster(wait: u32, quality: f64) -> World {
        let mut world = counter(Good::Shows, 1_000_000, 300.0);
        world.goods = Goods::new(3, basics(3 * UNIT, 0, 0));
        world.goods.produce(Good::Shows, SIMPLE, 5 * UNIT).unwrap();
        world.bots.quality[FINE] = quality;
        (world.bots.show_every[FINE], world.bots.rehearsal_days[FINE]) = (7, 7 - wait);
        world.bots.price[Good::Shows as usize].fill(300.0);
        world.bots.reach.fill(1000.0);
        world
    }

    #[test]
    fn fans_wait_for_a_better_concert() {
        assert_eq!(visit(&mut poster(2, 5.0)), None, "подождёт");
        assert_eq!(visit(&mut poster(2, 1.0)), Some(1.0), "ждать нечего");
        assert_eq!(visit(&mut poster(6, 1.8)), Some(1.0), "ждать слишком долго");
        let mut stranger = poster(2, 5.0);
        stranger.bots.reach[FINE] = 0.0;
        assert_eq!(visit(&mut stranger), Some(1.0), "о концерте не слышал");
        let mut off = poster(2, 5.0);
        off.config.switches.concerts = false;
        assert_eq!(visit(&mut off), Some(1.0));
    }

    /// Круг слышавших растёт вместе с охватом, и никто из него не выпадает.
    #[test]
    fn known_circle_grows_with_reach() {
        let mut world = World::new(default_config()).unwrap();
        let mut circle = |reach: f64| {
            world.bots.reach[7] = reach;
            (0..1000).filter(|&bot| world.knows_artist(bot, 7)).collect::<Vec<_>>()
        };
        let (small, large) = (circle(100.0), circle(500.0));
        assert!((70..130).contains(&small.len()) && (440..560).contains(&large.len()));
        assert!(small.iter().all(|bot| large.contains(bot)));
        assert_eq!(circle(1000.0).len(), 999, "все, кроме самого артиста");
    }
}
