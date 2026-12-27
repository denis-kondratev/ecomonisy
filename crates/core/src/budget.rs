//! Личный бюджет, накопления на вещи и вложения в инструменты (раздел 4 описания).

use serde::{Deserialize, Serialize};

use crate::choice::{Appetite, Shopper};
use crate::goods::{Qty, UNIT, to_qty, to_units};
use crate::market::Fair;
use crate::math::pow;
use crate::needs::{Need, PERSONAL};
use crate::rng::{Purpose, Rng};
use crate::{DAYS_PER_MONTH, Good, Money, SimError, World};

/// Копилка. Деньги остаются на счёте бота, но, пока он сыт, на другое не тратятся.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Savings {
    pub goal: Option<Good>,
    pub amount: Money,
    /// Какую вещь бот присмотрел: заметно худшую он уже не возьмёт. 0 – качество не важно.
    pub quality: f64,
    pub price: f64,
}

/// Чего бот хочет сегодня.
#[derive(Clone, Copy, Debug)]
struct Wish {
    good: Good,
    qty: Qty,
    price: f64,
    /// Польза на единицу цены, 0 – товар не нужен.
    value: f64,
    quality: f64,
    /// По какой цене бот берёт своё. `None` – чужое выгоднее.
    own_price: Option<f64>,
    /// Кто выбирает по качеству. `None` – берут самое дешёвое.
    shopper: Option<Shopper>,
}

impl Wish {
    /// Обычное желание: дешевле – лучше, своё берут первым.
    fn plain(good: Good, qty: Qty, price: f64, value: f64, own_price: f64) -> Self {
        Self { good, qty, price, value, quality: 1.0, own_price: Some(own_price), shopper: None }
    }

    /// Товар сегодня не нужен. Цена тогда не важна, и узнавать её незачем.
    fn nothing(good: Good) -> Self {
        Self::plain(good, 0, 0.0, 0.0, 0.0)
    }
}

impl World {
    pub(crate) fn go_shopping(&mut self, bot: usize, fair: &mut Fair, rng: &mut Rng) -> Result<(), SimError> {
        if self.is_hungry(bot) {
            // Отложенное снова можно тратить на еду. Цель остаётся.
            self.bots.need_savings[bot].amount = 0;
            self.bots.tool_savings[bot].amount = 0;
        }
        self.buy_for_needs(bot, fair, rng)?;
        self.invest_in_tools(bot, fair, rng)
    }

    /// Личные покупки из одного дневного бюджета: первым идёт товар с большей пользой на единицу цены.
    /// Голодный тратит больше обычного, но только на еду. Иначе, получив большие деньги, он за день
    /// спустил бы их на одежду и снова остался бы без еды.
    fn buy_for_needs(&mut self, bot: usize, fair: &mut Fair, rng: &mut Rng) -> Result<(), SimError> {
        let market = &self.config.market;
        let hunger = 1.0 - self.bots.satisfaction[Need::Food as usize][bot];
        let share = market.daily_share + (market.hungry_share - market.daily_share) * hunger;
        let budget = self.budget(bot, share);
        let usual = if self.config.switches.hunger_budget_for_food {
            self.budget(bot, market.daily_share)
        } else {
            budget
        };

        let pace = self.pace(bot, usual);
        let wishes = PERSONAL.map(|good| {
            let mut qty = self.whole_lots(good, self.wanted(good, bot));
            if good == Good::Phones && self.may_replace_phone(bot) {
                qty = UNIT;
            }
            if !self.is_available(good) {
                return Wish::nothing(good);
            }
            if good.is_hired() {
                return self.hiring_wish(good, bot, fair);
            }
            if self.may_renew(good, bot) {
                // Сколько из старых вещей стоит сменить, решится у прилавка.
                qty += self.whole_lots(good, self.goods.own(good, bot));
            }
            // На одном рынке число бросков за едой меняет, каких портных увидит бот: там ищут всегда.
            let always = !self.config.switches.distance;
            let mut appetite = None;
            let price = match good {
                Good::Food | Good::Clothes if always => self.find_offers(good, bot, fair, rng),
                _ if qty == 0 => return Wish::nothing(good),
                Good::Food => self.find_offers(good, bot, fair, rng),
                Good::Clothes | Good::Furniture | Good::Phones | Good::Shows
                    if self.is_hopeless(good, bot, (usual, pace), fair, &mut appetite) =>
                {
                    fair.offers_mut(good).clear();
                    self.local_price(good, bot)
                }
                // Отдельная случайность: новинки не должны менять, каких продавцов еды видит бот.
                _ => {
                    let purpose = match good {
                        Good::Clothes => Purpose::ClothesOffers,
                        Good::Shows => Purpose::ShowOffers,
                        Good::Furniture => Purpose::FurnitureOffers,
                        _ => Purpose::PhoneOffers,
                    };
                    let mut rng = self.rng(bot, purpose);
                    self.find_offers(good, bot, fair, &mut rng)
                }
            };
            let concerts = good == Good::Shows && !fair.concerts.is_empty();
            if qty > 0 && (self.is_judged_by_quality(good) || concerts) {
                return self.weighed_wish(good, bot, qty, (usual, pace), appetite, fair);
            }
            if qty == 0 {
                return Wish::nothing(good);
            }
            Wish::plain(good, qty, price, self.benefit(good, bot) / price, self.local_price(good, bot))
        });
        if self.is_review_day(bot) {
            self.bots.need_savings[bot] =
                self.reviewed(bot, &self.bots.need_savings[bot], &wishes, usual, pace);
        }
        let mut spent = 0;
        for place in shopping_order(&wishes).into_iter().flatten() {
            let wish = &wishes[place];
            let limit = if wish.good == Good::Food { budget } else { usual };
            spent += self.obtain(bot, wish, limit, (limit - spent).max(0), fair)?;
        }
        Ok(())
    }

    /// Сколько сытый бот может откладывать в день: на вещи остаётся то, что не уходит на еду.
    pub(crate) fn pace(&self, bot: usize, usual: Money) -> Money {
        let food_cost = match self.own_trade(bot) {
            Some(Good::Food) => 0.0,
            _ => self.config.consumption.food_per_day * self.local_price(Good::Food, bot),
        };
        self.daily_saving(usual).min(usual - food_cost as Money).max(0)
    }

    /// Не нашёл бы ничего подходящего, даже обойдя весь рынок. Телефоны и билеты проверяем, только пока никто не
    /// распродался: иначе пропущенный поиск изменил бы то, что увидят следующие.
    /// Оценку бота оставляет в `appetite`: она ещё пригодится у прилавка.
    fn is_hopeless(
        &self,
        good: Good,
        bot: usize,
        (usual, pace): (Money, Money),
        fair: &Fair,
        appetite: &mut Option<Appetite>,
    ) -> bool {
        // Свою вещь мастер ценит не по той цене, которую просит с других.
        if !self.is_judged_by_quality(good) || self.has_goods(good, bot) {
            return false;
        }
        let mut shopper = self.shopper(good, bot, usual, pace);
        if self.config.switches.distance {
            if !self.is_review_day(bot) {
                // Копилки ещё не хватает и на самое дешёвое: до следующего пересмотра бот просто откладывает.
                let savings = &self.bots.need_savings[bot];
                let saved = if savings.goal == Some(good) { savings.amount } else { 0 };
                shopper.limit = shopper.limit.min((usual + saved) as f64);
            }
        } else if good != Good::Furniture && !fair.is_fresh(good) {
            return false;
        }
        let appetite = appetite.insert(self.appetite(good, &shopper));
        !self.may_find(good, &shopper, appetite, fair)
    }

    /// Нанять мастера на часть дня: построить дом, вылечиться или взять урок. Голодному не до того.
    fn hiring_wish(&self, good: Good, bot: usize, fair: &mut Fair) -> Wish {
        fair.offers_mut(good).clear();
        let shopper = Shopper::plain(bot);
        let is_needed = good != Good::Medicine || self.bots.illness[bot] > 0.0;
        if !is_needed || self.is_hungry(bot) {
            return Wish::nothing(good);
        }
        let appetite = self.appetite(good, &shopper);
        if !self.may_find(good, &shopper, &appetite, fair) {
            return Wish::nothing(good);
        }
        let purpose = match good {
            Good::Medicine => Purpose::MedicineOffers,
            Good::Lessons => Purpose::LessonOffers,
            _ => Purpose::HousingOffers,
        };
        let mut rng = self.rng(bot, purpose);
        let mut price = self.find_offers(good, bot, fair, &mut rng);
        let market_price = self.local_price(good, bot);
        // Дом себе построить и вылечить себя можно, а выучить самого себя – нет.
        let own_price = (good != Good::Lessons).then_some(market_price);
        if own_price.is_none() {
            let Some(&cheapest) = fair.offers_mut(good).first() else {
                return Wish::nothing(good);
            };
            price = cheapest.full_price(good, 1.0);
        }
        let qty = self.worth_taking_with(good, &appetite, 1.0, price);
        let value = if qty > 0 { self.benefit(good, bot) / price } else { 0.0 };
        Wish { shopper: Some(shopper), own_price, ..Wish::plain(good, qty, price, value, market_price) }
    }

    /// С чем бот подходит к прилавку: сколько может отложить и на что уже копит.
    fn shopper(&self, good: Good, bot: usize, usual: Money, pace: Money) -> Shopper {
        let savings = &self.bots.need_savings[bot];
        let is_goal = savings.goal == Some(good);
        // В день пересмотра бот выбирает заново, без оглядки на старую цель.
        let is_open = self.is_review_day(bot);
        let saves = self.config.switches.saving && !good.is_service() && (is_goal || is_open);
        let ahead = if saves { pace as f64 * self.config.market.max_saving_days } else { 0.0 };
        let saved = if is_goal || is_open { savings.amount } else { 0 };
        Shopper {
            bot,
            pace: pace as f64,
            limit: (saved as f64 + ahead).max((usual + saved) as f64),
            target: if is_goal && !is_open { savings.quality } else { 0.0 },
        }
    }

    /// Желание, в котором важно качество или стоит подумать о концерте.
    fn weighed_wish(
        &self,
        good: Good,
        bot: usize,
        qty: Qty,
        (usual, pace): (Money, Money),
        appetite: Option<Appetite>,
        fair: &mut Fair,
    ) -> Wish {
        let savings = &self.bots.need_savings[bot];
        let is_goal = savings.goal == Some(good) && !self.is_review_day(bot);
        let shopper = self.shopper(good, bot, usual, pace);
        if good == Good::Shows {
            self.add_known_concerts(bot, fair);
        }
        let judged = self.is_judged_by_quality(good);
        let choice =
            if judged { self.choose(good, &shopper, appetite, fair) } else { self.cheapest_show(bot, fair) };
        if good == Good::Shows && self.waits_for_concert(&shopper, choice, fair) {
            fair.offers_mut(good).clear();
            return Wish::nothing(good);
        }
        let (price, toll, quality, own) = match choice {
            Some(choice) => (choice.price, choice.toll, choice.quality, choice.own),
            // Сегодня подходящего не видно, но копить бот не бросает.
            None if is_goal => (savings.price, 0.0, savings.quality, false),
            None => return Wish::nothing(good),
        };
        let benefit = if judged { self.benefit_of(good, bot, quality) } else { self.benefit(good, bot) };
        Wish {
            good,
            qty,
            price,
            value: benefit / (price + toll),
            quality,
            own_price: own.then_some(price),
            shopper: judged.then_some(shopper),
        }
    }

    /// Инструменты – вложение с отдельным бюджетом: бот докупает их, пока они окупаются за заданный срок,
    /// а потом собирает на машину, если она нужна.
    fn invest_in_tools(&mut self, bot: usize, fair: &mut Fair, rng: &mut Rng) -> Result<(), SimError> {
        if !self.works_for_self(bot) {
            return Ok(());
        }
        if self.has_firm(bot) {
            return self.equip_firm(bot, fair, rng);
        }
        // Не нужны даже самые дешёвые: искать незачем. Для остальных покупателей это ничего не меняет.
        if (self.config.switches.distance || fair.is_fresh(Good::Tools))
            && self.missing_for_machine(bot) == 0
            && self.whole_lots(Good::Tools, self.profitable_tools(bot, self.cheapest_tools(bot, fair))) == 0
        {
            if self.is_review_day(bot) {
                self.bots.tool_savings[bot] = Savings::default();
            }
            return Ok(());
        }
        let budget = self.budget(bot, self.config.market.tools_share);
        let price = if self.only_saves_for_tools(bot, budget, fair) {
            fair.offers_mut(Good::Tools).clear();
            fair.cheapest(Good::Tools)
        } else {
            self.find_offers(Good::Tools, bot, fair, rng)
        };
        let working = self.whole_lots(Good::Tools, self.profitable_tools(bot, price));
        let qty = working + self.missing_for_machine(bot);
        let value = if qty > 0 { 1.0 } else { 0.0 };
        let wish = Wish::plain(Good::Tools, qty, price, value, self.local_price(Good::Tools, bot));
        if self.is_review_day(bot) {
            let pace = self.daily_saving(budget);
            self.bots.tool_savings[bot] =
                self.reviewed(bot, &self.bots.tool_savings[bot], &[wish], budget, pace);
        }
        if qty > 0 {
            let before = self.goods.own(Good::Tools, bot);
            self.obtain(bot, &wish, budget, budget, fair)?;
            self.buy_machine_tools(bot, working, self.goods.own(Good::Tools, bot) - before)?;
        }
        Ok(())
    }

    /// Денег не хватит и на самый дешёвый инструмент, а копить или нет, решают в день пересмотра. На одном рынке
    /// ищут всё равно: там от этого зависит, кого увидят следующие.
    fn only_saves_for_tools(&self, bot: usize, budget: Money, fair: &Fair) -> bool {
        let good = Good::Tools;
        let savings = &self.bots.tool_savings[bot];
        let saved = if savings.goal == Some(good) { savings.amount } else { 0 };
        self.config.switches.distance
            && !self.is_review_day(bot)
            && !self.has_goods(good, bot)
            && ((budget + saved) as f64) < fair.cheapest(good)
    }

    /// Дешевле инструментов сегодня не увидит никто.
    pub(crate) fn cheapest_tools(&self, bot: usize, fair: &Fair) -> f64 {
        if self.config.switches.distance {
            let good = Good::Tools;
            let own = if self.has_goods(good, bot) { self.local_price(good, bot) } else { f64::INFINITY };
            let far = fair.cheapest(good) + self.toll(good, bot, self.shortest_road());
            return fair.cheapest_in(good, self.village(bot)).min(far).min(own);
        }
        fair.cheapest(Good::Tools).min(self.local_price(Good::Tools, bot))
    }

    /// Откладывает на вещь, если она – цель, берёт своё, остальное покупает. Сначала тратится копилка.
    /// Возвращает, сколько ушло из `left` – остатка дневного бюджета `budget`.
    fn obtain(
        &mut self,
        bot: usize,
        wish: &Wish,
        budget: Money,
        left: Money,
        fair: &Fair,
    ) -> Result<Money, SimError> {
        let good = wish.good;
        let is_goal = self.savings(good, bot).goal == Some(good);
        let mut added = 0;
        if is_goal && !self.is_hungry(bot) {
            // Больше цены одной вещи копить незачем.
            let missing = (wish.price.ceil() as Money - self.savings(good, bot).amount).max(0);
            added = self.daily_saving(budget).min(left).min(missing);
            self.savings(good, bot).amount += added;
        }
        let saved = if is_goal { self.savings(good, bot).amount } else { 0 };
        let available = left - added + saved;
        let (taken, taken_cost) = self.take_own(bot, wish, available, fair)?;
        let (wanted, left) = (wish.qty - taken, available - taken_cost);
        let cost = taken_cost + self.buy(good, bot, wanted, left, fair, wish.shopper.as_ref())?;
        let from_savings = cost.min(saved);
        self.savings(good, bot).amount -= from_savings;
        Ok(added + cost - from_savings)
    }

    /// Своя вещь тоже расходует бюджет, по рыночной цене: иначе портной одевался бы даром.
    /// Деньги при этом остаются у бота, а взятое считается доходом.
    fn take_own(
        &mut self,
        bot: usize,
        wish: &Wish,
        budget: Money,
        fair: &Fair,
    ) -> Result<(Qty, Money), SimError> {
        let (good, mut wanted) = (wish.good, wish.qty);
        let Some(price) = wish.own_price else {
            return Ok((0, 0));
        };
        if let Some(shopper) = &wish.shopper {
            wanted = wanted.min(self.worth_taking(good, shopper, wish.quality, price));
        }
        let affordable = to_qty(budget as f64 / price);
        let qty = self.whole_lots(good, wanted.min(affordable).min(self.own_shelf(good, bot)));
        if qty > 0 {
            self.discard_old_phone(good, bot)?;
            self.discard_old_things(good, bot, qty)?;
            self.goods.hand_over(good, bot, bot, qty)?;
            fair.note_sold_out(good, !self.has_goods(good, bot));
        }
        if self.is_trade_of(good, bot) {
            self.bots.price_search[bot].record_own_use(qty);
            self.bots.taken_today[bot] += qty;
        }
        let cost = to_units(qty) * price;
        self.bots.income_today[bot] += cost;
        self.charge_cargo(good, bot, qty);
        self.note_cargo_sale(good, bot, cost);
        self.note_own_use(good, bot, qty, cost);
        Ok((qty, (cost.ceil() as Money).min(budget)))
    }

    /// Раз в месяц бот заново выбирает цель: самую полезную вещь, на которую не хватает дневного бюджета.
    /// Если вещь уже не нужна, по карману без накоплений или за разумный срок на неё не скопить,
    /// отложенное снова становится обычными деньгами.
    fn reviewed(
        &self,
        bot: usize,
        savings: &Savings,
        wishes: &[Wish],
        budget: Money,
        pace: Money,
    ) -> Savings {
        if !self.config.switches.saving {
            return Savings::default();
        }
        let reach = |good: Good| {
            let days = match good {
                // Кто выбирает по качеству, у того срок уже учтён в том, сколько вещь для него стоит.
                Good::Phones if !self.is_judged_by_quality(good) => self.phone_patience(bot),
                _ => self.config.market.max_saving_days,
            };
            savings.amount as f64 + pace as f64 * days
        };
        let goal = wishes
            .iter()
            .filter(|wish| self.config.goods.get(wish.good).whole_units && wish.value > 0.0)
            // На билет не копят: сегодня не по карману – бот никуда не идёт.
            .filter(|wish| !wish.good.is_service())
            .filter(|wish| wish.price > budget as f64 && wish.price <= reach(wish.good))
            .max_by(|a, b| a.value.total_cmp(&b.value));
        let Some(wish) = goal else {
            return Savings::default();
        };
        let (quality, price) = if wish.shopper.is_some() { (wish.quality, wish.price) } else { (0.0, 0.0) };
        Savings { goal: Some(wish.good), amount: savings.amount, quality, price }
    }

    fn daily_saving(&self, budget: Money) -> Money {
        (budget as f64 * self.config.market.saving_share) as Money
    }

    fn savings(&mut self, good: Good, bot: usize) -> &mut Savings {
        match good {
            Good::Tools => &mut self.bots.tool_savings[bot],
            _ => &mut self.bots.need_savings[bot],
        }
    }

    /// День месяца, когда бот пересматривает цели и профессию. У каждого свой.
    pub(crate) fn is_review_day(&self, bot: usize) -> bool {
        self.day % DAYS_PER_MONTH == self.bots.review_day[bot]
    }

    /// Доля всех денег бота, но не больше того, что не отложено.
    pub(crate) fn budget(&self, bot: usize, share: f64) -> Money {
        let money = self.money(bot);
        let free = money - self.bots.need_savings[bot].amount - self.bots.tool_savings[bot].amount;
        ((money as f64 * share) as Money).min(free)
    }

    /// Округляет вниз до целых штук, если товар не делится.
    pub(crate) fn whole_lots(&self, good: Good, qty: Qty) -> Qty {
        if self.config.goods.get(good).whole_units { qty - qty % UNIT } else { qty }
    }

    /// Наименьшее количество, которое можно продать.
    pub(crate) fn lot(&self, good: Good) -> Qty {
        if self.config.goods.get(good).whole_units { UNIT } else { 1 }
    }

    /// Сколько ещё инструментов окупится при такой цене и сегодняшней загрузке.
    ///
    /// Инструмент окупается, если `прирост дневной выручки * payback >= цена`. Прирост выручки –
    /// производная выпуска по капиталу, отсюда предельный размер капитала.
    pub(crate) fn profitable_tools(&self, bot: usize, tool_price: f64) -> Qty {
        // Кто сегодня не работал, тому инструменты не окупятся ни по какой цене. Артисту они не нужны.
        let labor = self.workload(bot);
        if labor == 0.0 || self.is_jobless(bot) || !self.bots.profession[bot].uses_tools() {
            return 0;
        }
        let production = &self.config.production;
        let owned = self.goods.own(Good::Tools, bot);
        let exponent = production.capital_exponent;
        let revenue_at_unit_capital = if self.bots.profession[bot] == Good::Trade {
            // Повозка побольше привезёт больше того же груза.
            self.bots.income[bot].max(0.0) / self.capital_factor(bot)
        } else {
            self.full_output(bot) / self.capital_factor(bot)
                * self.labor_factor(bot, labor)
                * self.health(bot)
                * self.speedup_with_tools(bot)
                * self.making_price(bot)
        };
        let gain = exponent * revenue_at_unit_capital * self.config.market.tool_payback_days / tool_price;
        // Инструментов уже хватает: `gain < капитал^(1 - exponent)`. Точную степень тогда можно не считать.
        let enough = (production.bare_hands + to_units(owned)) / self.capital_factor(bot);
        if gain < enough * (1.0 - 1e-6) {
            return 0;
        }
        let capital = pow(gain, 1.0 / (1.0 - exponent));
        (to_qty(capital - production.bare_hands) - owned).max(0)
    }
}

/// Дорога за инструментами.
impl World {
    /// Окупится ли хотя бы один инструмент, если отнести на него всю дорогу. Для задуманной машины вместо выгоды
    /// от инструмента берём выгоду от неё самой.
    pub(crate) fn is_tool_worth(&self, bot: usize, price: f64) -> bool {
        self.profitable_tools(bot, price) >= UNIT
            || (self.missing_for_machine(bot) > 0 && self.would_machine_pay(bot, price))
    }
}

/// В каком порядке исполнять желания: от самых полезных, ненужное пропуская. Переставляются номера, а не сами
/// желания: те велики. Билеты, телефоны, дом и мебель не покупают вперёд еды, даже если они выгоднее. Одежда
/// спорит с едой на равных, как и раньше.
fn shopping_order(wishes: &[Wish; PERSONAL.len()]) -> [Option<usize>; PERSONAL.len()] {
    let mut order = [None; PERSONAL.len()];
    let mut count = 0;
    for (place, wish) in wishes.iter().enumerate().filter(|(_, wish)| wish.value > 0.0) {
        let is_better = |other: &Option<usize>| other.is_some_and(|other| wishes[other].value >= wish.value);
        let before = order[..count].iter().take_while(|other| is_better(other)).count();
        order.copy_within(before..count, before + 1);
        order[before] = Some(place);
        count += 1;
    }
    let position = |wanted: fn(Good) -> bool| {
        order[..count].iter().flatten().position(|&place| wanted(wishes[place].good))
    };
    let food = position(|good| good == Good::Food);
    let pleasure = position(|good| !matches!(good, Good::Food | Good::Clothes | Good::Tools));
    if let (Some(food), Some(pleasure)) = (food, pleasure)
        && pleasure < food
    {
        order[pleasure..=food].rotate_right(1);
    }
    order
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::goods::basics;

    const CLOTHES: usize = Good::Clothes as usize;
    const TOOLS: usize = Good::Tools as usize;
    const BUYER: usize = 0;
    const SELLER: usize = 1;
    const REVIEW_DAY: u32 = 5;

    /// Сытый покупатель без запасов и продавец, у которого всего по 100 штук.
    /// Дневной бюджет покупателя на личные покупки – 1000.
    fn shop() -> World {
        let mut config = default_config();
        config.population = 2;
        config.initial_money.mean = 100_000;
        config.initial_money.deviation = 0;
        config.market.daily_share = 0.01;
        config.market.saving_share = 0.5;
        // Здесь речь об одежде и инструментах, дом и мебель проверяет `home.rs`.
        (config.switches.housing, config.switches.furniture) = (false, false);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(2, [0; Good::COUNT]);
        world.bots.profession = vec![Good::Clothes, Good::Food];
        world.bots.review_day.fill(REVIEW_DAY);
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        for good in Good::ALL {
            world.goods.produce(good, SELLER, 100 * UNIT).unwrap();
        }
        set_prices(&mut world, [200.0, 3000.0, 8000.0]);
        world
    }

    fn set_prices(world: &mut World, prices: [f64; 3]) {
        world.market_price[..3].copy_from_slice(&prices);
        for (own, price) in world.bots.price.iter_mut().zip(prices) {
            own.fill(price);
        }
    }

    /// Покупатель заходит на рынок в день `day`.
    fn visit(world: &mut World, day: u32) {
        world.day = day;
        let mut fair = world.open_fair();
        let mut rng = world.rng(BUYER, crate::rng::Purpose::Offers);
        world.go_shopping(BUYER, &mut fair, &mut rng).unwrap();
        world.goods.verify().unwrap();
        world.ledger.verify().unwrap();
    }

    fn bought(world: &World, good: Good) -> Qty {
        world.goods.own(good, BUYER)
    }

    /// Денег хватает только на что-то одно, и вкусы решают, на что именно.
    #[test]
    fn needs_compete_for_one_budget() {
        let first_choice = |change: fn(&mut World)| {
            let mut world = shop();
            world.config.market.hungry_share = world.config.market.daily_share;
            set_prices(&mut world, [1000.0, 1000.0, 8000.0]);
            world.bots.satisfaction[Need::Food as usize][BUYER] = 0.4;
            world.bots.satisfaction[Need::Clothes as usize][BUYER] = 0.5;
            change(&mut world);
            visit(&mut world, 1);
            assert_eq!(world.money(BUYER), 99_000);
            assert_eq!(bought(&world, Good::Food) + bought(&world, Good::Clothes), UNIT);
            if bought(&world, Good::Food) > 0 { Good::Food } else { Good::Clothes }
        };
        assert_eq!(first_choice(|_| {}), Good::Food);
        assert_eq!(first_choice(|w| w.config.needs.clothes.preference = 30.0), Good::Clothes);
        assert_eq!(first_choice(|w| w.config.needs.clothes.effect = 1.0), Good::Clothes);
        // При весе 15 исход решает строгость порядка и порог закрытой потребности.
        assert_eq!(first_choice(|w| w.config.needs.clothes.preference = 15.0), Good::Food);
        assert_eq!(
            first_choice(|w| {
                w.config.needs.clothes.preference = 15.0;
                w.config.needs.order = 0.0;
            }),
            Good::Clothes
        );
        assert_eq!(
            first_choice(|w| {
                w.config.needs.clothes.preference = 15.0;
                w.config.needs.threshold = 0.2;
            }),
            Good::Clothes
        );
        // Сильный голод перебивает любой вкус.
        assert_eq!(
            first_choice(|w| {
                w.config.needs.clothes.preference = 100.0;
                w.bots.satisfaction[Need::Food as usize][BUYER] = 0.0;
            }),
            Good::Food
        );
    }

    /// Свой товар и покупки идут из одного бюджета: второго дневного лимита у портного нет.
    #[test]
    fn own_clothes_spend_the_same_budget() {
        let mut world = shop();
        set_prices(&mut world, [200.0, 300.0, 8000.0]);
        world.goods.produce(Good::Clothes, BUYER, 2 * UNIT).unwrap();
        world.config.consumption.food_stock_days = 1.0;
        visit(&mut world, 1);
        // Бюджет 1000: еда за 200, две свои вещи по рыночной цене 300 и ни одной чужой.
        assert_eq!(bought(&world, Good::Food), UNIT);
        assert_eq!(bought(&world, Good::Clothes), 2 * UNIT);
        assert_eq!(world.goods.shop(Good::Clothes, BUYER), 0);
        assert_eq!(world.money(BUYER), 99_800);
        assert_eq!(world.bots.income_today[BUYER], 600.0, "взятое себе – тоже доход");
    }

    /// Иначе портной без денег складывал бы всё в гардероб и голодал.
    #[test]
    fn poor_tailor_does_not_keep_clothes() {
        let mut world = shop();
        let all = world.money(BUYER);
        world.ledger.transfer(world.bots.accounts[BUYER], world.bots.accounts[SELLER], all).unwrap();
        world.goods.produce(Good::Clothes, BUYER, 50 * UNIT).unwrap();
        visit(&mut world, 1);
        assert_eq!(bought(&world, Good::Clothes), 0);
    }

    /// Бюджет 1000, половину бот откладывает на вещь за 2900.
    #[test]
    fn bot_saves_for_a_goal_and_buys_it() {
        let mut world = shop();
        set_prices(&mut world, [200.0, 2900.0, 8000.0]);
        visit(&mut world, 1);
        assert_eq!(world.bots.need_savings[BUYER], Savings::default(), "цель выбирают раз в месяц");

        visit(&mut world, REVIEW_DAY);
        assert_eq!(world.bots.need_savings[BUYER].goal, Some(Good::Clothes));
        let start = world.money(BUYER);
        let mut days = 1;
        while bought(&world, Good::Clothes) == 0 {
            assert_eq!(world.money(BUYER), start, "отложенное остаётся на счёте");
            assert!(world.bots.need_savings[BUYER].amount <= 500 * days);
            days += 1;
            visit(&mut world, REVIEW_DAY + days as u32);
        }
        assert_eq!(bought(&world, Good::Clothes), UNIT);
        assert_eq!(world.money(BUYER), start - 2900);
        // Остаток дневного бюджета добавляется в день покупки, поэтому шести дней не нужно.
        assert_eq!(days, 5);
        assert!(world.bots.need_savings[BUYER].amount < 500);
        assert_eq!(world.bots.need_savings[BUYER].goal, Some(Good::Clothes), "дальше копит на следующую");
    }

    #[test]
    fn richer_bot_saves_faster() {
        let days_to_buy = |share: f64| {
            let mut world = shop();
            world.config.market.daily_share = share;
            (0..100)
                .find(|day| {
                    visit(&mut world, REVIEW_DAY + day);
                    bought(&world, Good::Clothes) > 0
                })
                .unwrap()
        };
        assert!(days_to_buy(0.02) < days_to_buy(0.01));
    }

    #[test]
    fn saved_money_is_not_spent_until_hunger() {
        let mut world = shop();
        world.bots.need_savings[BUYER] =
            Savings { goal: Some(Good::Clothes), amount: 60_000, ..Savings::default() };
        world.bots.tool_savings[BUYER] =
            Savings { goal: Some(Good::Tools), amount: 39_500, ..Savings::default() };
        set_prices(&mut world, [30_000.0, 1e9, 1e9]);
        visit(&mut world, 1);
        let spent = 100_000 - world.money(BUYER);
        assert!(spent > 400 && spent <= 500, "бюджет 1000, но свободны только 500: {spent}");

        world.bots.satisfaction[Need::Food as usize][BUYER] = 0.1;
        visit(&mut world, 2);
        assert!(world.money(BUYER) < 20_000, "голодный тратит отложенное на еду");
        assert_eq!(
            world.bots.need_savings[BUYER],
            Savings { goal: Some(Good::Clothes), ..Savings::default() }
        );
        assert_eq!(world.bots.tool_savings[BUYER].amount, 0);
    }

    /// Каждый месяц цель выбирается заново, поэтому застрять на ней нельзя.
    #[test]
    fn hopeless_or_needless_goals_are_dropped() {
        let after_review = |change: fn(&mut World)| {
            let mut world = shop();
            visit(&mut world, REVIEW_DAY);
            assert!(world.bots.need_savings[BUYER].amount > 0);
            change(&mut world);
            visit(&mut world, REVIEW_DAY + DAYS_PER_MONTH);
            world.bots.need_savings[BUYER].clone()
        };
        assert!(after_review(|_| {}).goal.is_some());
        let dropped = Savings::default();
        assert_eq!(after_review(|w| set_prices(w, [200.0, 1e6, 8000.0])), dropped, "цена убежала");
        assert_eq!(after_review(|w| w.config.consumption.wardrobe = 0.5), dropped, "уже не нужно");
        assert_eq!(after_review(|w| set_prices(w, [1500.0, 3000.0, 8000.0])), dropped, "всё уходит на еду");
    }

    #[test]
    fn saving_can_be_switched_off() {
        let mut world = shop();
        world.config.switches.saving = false;
        for day in 0..60 {
            visit(&mut world, REVIEW_DAY + day);
        }
        assert_eq!(bought(&world, Good::Clothes), 0);
        assert_eq!(world.bots.need_savings[BUYER], Savings::default());
    }

    /// Рабочий день и цена товара, при которой окупается много инструментов.
    fn busy_shop() -> World {
        let mut world = shop();
        world.bots.labor[BUYER] = 1.0;
        world.bots.price[CLOTHES][BUYER] = 100_000.0;
        world.config.market.tools_share = 0.05;
        world
    }

    #[test]
    fn tools_are_bought_within_their_own_budget() {
        let mut world = busy_shop();
        set_prices(&mut world, [200.0, 100_000.0, 2000.0]);
        world.config.market.daily_share = 0.0;
        world.config.market.hungry_share = 0.0;
        assert!(world.profitable_tools(BUYER, 2000.0) > 10 * UNIT);
        visit(&mut world, 1);
        assert_eq!(bought(&world, Good::Tools), 2 * UNIT, "бюджет 5000, целая штука стоит 2000");
        assert_eq!(world.money(BUYER), 96_000);
        assert_eq!(world.sales_today[TOOLS].revenue, 4000);

        world.config.market.tool_payback_days = 0.0;
        visit(&mut world, 2);
        assert_eq!(bought(&world, Good::Tools), 2 * UNIT, "не окупаются – не нужны");
    }

    #[test]
    fn bot_saves_for_tools_while_they_pay_back() {
        let mut world = busy_shop();
        visit(&mut world, REVIEW_DAY);
        assert_eq!(world.bots.tool_savings[BUYER].goal, Some(Good::Tools));
        assert_eq!(bought(&world, Good::Tools), 0);
        let mut stopped = world.clone();
        let mut retrained = world.clone();
        for day in 1..5 {
            visit(&mut world, REVIEW_DAY + day);
        }
        assert_eq!(bought(&world, Good::Tools), UNIT);

        // Работы нет: через месяц бот перестаёт копить.
        stopped.bots.labor[BUYER] = 0.0;
        visit(&mut stopped, REVIEW_DAY + DAYS_PER_MONTH);
        assert_eq!(stopped.bots.tool_savings[BUYER], Savings::default());

        retrained.change_profession(BUYER, Good::Food).unwrap();
        assert_eq!(retrained.bots.tool_savings[BUYER], Savings::default());
    }

    /// Иначе инструментальщик казался бы беднее: износ вычитается, а взятое не засчитано.
    #[test]
    fn own_tools_count_as_income() {
        let mut world = busy_shop();
        world.bots.profession[BUYER] = Good::Tools;
        set_prices(&mut world, [200.0, 1e9, 4000.0]);
        world.config.market.tool_payback_days = 3600.0;
        world.goods.produce(Good::Tools, BUYER, UNIT).unwrap();
        visit(&mut world, 1);
        assert_eq!(bought(&world, Good::Tools), UNIT);
        assert_eq!(world.goods.shop(Good::Tools, BUYER), 0, "сначала своё");
        assert_eq!(world.bots.income_today[BUYER], 4000.0);
    }

    #[test]
    fn tools_are_wanted_only_if_they_pay_back() {
        let mut world = shop();
        world.bots.labor[BUYER] = 1.0;
        let price = 8000.0;
        let wanted = world.profitable_tools(BUYER, price);
        assert!(wanted > 0);
        assert!(world.profitable_tools(BUYER, price * 2.0) < wanted);
        assert_eq!(world.profitable_tools(BUYER, price * 1000.0), 0);

        // Последняя купленная доля окупается ровно за заданный срок.
        world.goods = Goods::new(2, basics(0, 0, wanted));
        assert!(world.profitable_tools(BUYER, price) <= 1);
        let before = world.full_output(BUYER);
        world.goods = Goods::new(2, basics(0, 0, wanted + 10));
        let extra = (world.full_output(BUYER) - before) * world.price(Good::Clothes, BUYER);
        let payback = price * 0.01 / extra;
        assert!((payback / world.config.market.tool_payback_days - 1.0).abs() < 0.02, "{payback}");

        world.bots.labor[BUYER] = 0.0;
        assert_eq!(world.profitable_tools(BUYER, 1.0), 0, "без работы не окупится ничего");
    }

    /// Билет выгоднее еды, но бюджет сначала идёт на еду.
    #[test]
    fn food_is_bought_before_tickets() {
        let mut world = shop();
        let shows = Good::Shows as usize;
        world.market_price[shows] = 100.0;
        world.bots.price[shows].fill(100.0);
        world.bots.satisfaction[Need::Pleasure as usize].fill(0.0);
        world.config.consumption.food_stock_days = 1.0;
        let mut poor = world.clone();
        visit(&mut world, 1);
        assert_eq!(bought(&world, Good::Food), UNIT);
        assert_eq!(bought(&world, Good::Shows), UNIT);

        poor.config.market.daily_share = 0.001;
        visit(&mut poor, 1);
        assert_eq!(bought(&poor, Good::Food), UNIT / 2, "бюджет 100, еда стоит 200");
        assert_eq!(bought(&poor, Good::Shows), 0);
    }

    #[test]
    fn nobody_saves_for_a_ticket() {
        let mut world = shop();
        world.config.consumption.wardrobe = 0.5;
        world.market_price[Good::Shows as usize] = 5000.0;
        world.bots.price[Good::Shows as usize].fill(5000.0);
        world.bots.satisfaction[Need::Pleasure as usize].fill(0.0);
        visit(&mut world, REVIEW_DAY);
        assert_eq!(world.bots.need_savings[BUYER], Savings::default());
    }

    /// Голодный с большой выручкой наедается, но не спускает всё за день на одежду.
    #[test]
    fn hungry_bot_overspends_only_on_food() {
        let clothes_after = |only_food: bool| {
            let mut world = shop();
            // Речь о бюджете, а не о том, стоит ли вещь своих денег.
            world.config.switches.quality = false;
            world.config.switches.hunger_budget_for_food = only_food;
            world.config.switches.saving = false;
            world.bots.satisfaction[Need::Food as usize][BUYER] = 0.3;
            world.bots.satisfaction[Need::Clothes as usize][BUYER] = 0.0;
            visit(&mut world, 1);
            assert!(bought(&world, Good::Food) > 0);
            bought(&world, Good::Clothes)
        };
        assert!(clothes_after(false) >= 3 * UNIT, "{}", clothes_after(false));
        assert_eq!(clothes_after(true), 0, "обычного бюджета на одежду не хватает");
    }
}
