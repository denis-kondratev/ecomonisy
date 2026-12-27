//! Торговцы: покупают товар в одном селе и везут туда, где он дороже (раздел 6 описания).
//!
//! Груз лежит на полке торговца, как товар мастера, поэтому входит в ту же сверку. Пока торговец в дороге,
//! груз не продаётся.

use serde::{Deserialize, Serialize};

use crate::goods::{Qty, UNIT, to_qty, to_units};
use crate::market::{Fair, Purchase};
use crate::rng::Purpose;
use crate::search::PriceSearch;
use crate::{Good, Money, SimError, World};

/// Повозка торговца.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Cart {
    /// Куда бот едет и сколько дней осталось. `None` – он в селе.
    pub heading: Option<u8>,
    pub days_left: u32,
    /// Выбранный рейс.
    pub route: Option<Route>,
    /// Что лежит в повозке. Остатки прошлой профессии сюда не входят.
    pub cargo: Option<Good>,
    /// Сколько торговец заплатил за единицу груза.
    pub unit_paid: f64,
    /// Сколько дней груз лежит на прилавке.
    pub days_on_sale: u32,
    /// Не хватило ли в последнем рейсе места: только тогда повозка побольше принесла бы больше.
    pub was_full: bool,
    /// Плата за груз, который пришлось выбросить или оставить себе вечером: войдёт в завтрашний доход.
    pub written_off: f64,
    /// Для отчётов: когда начался рейс, сколько куплено и что за него выручено.
    started_on: u32,
    loaded: Qty,
    revenue: f64,
}

/// Рейс, который торговец считает самым выгодным.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Route {
    pub good: Good,
    pub from: u8,
    pub to: u8,
    /// Почём на месте продают вещь качества 1, по увиденной цене.
    pub price: f64,
    /// Сколько единиц торговец рассчитывает продавать в день.
    pub daily_sales: f64,
    /// Сколько он рассчитывает взять.
    pub qty: f64,
    pub profit_per_day: f64,
}

/// Законченный рейс. Нужен только для отчётов.
#[derive(Clone, Copy, Debug)]
pub struct Trip {
    pub trader: usize,
    pub good: Good,
    pub from: usize,
    pub to: usize,
    /// От покупки груза до последней продажи.
    pub days: u32,
    pub qty: Qty,
    pub paid: f64,
    pub revenue: f64,
    /// Торговец сменил профессию раньше, чем всё продал.
    pub abandoned: bool,
}

/// Что видно о повозке снаружи.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct CartView {
    pub cargo: Option<Good>,
    pub units: f64,
    /// Куда едет и сколько дней осталось.
    pub heading: Option<usize>,
    pub days_left: u32,
}

/// Прилавки одного товара в одном селе утром.
#[derive(Clone, Copy, Default)]
struct Counter {
    sellers: u32,
    stock: Qty,
}

impl World {
    /// Торгует ли бот: ученик ещё нет.
    pub(crate) fn is_trader(&self, bot: usize) -> bool {
        self.bots.profession[bot] == Good::Trade && !self.is_training(bot)
    }

    pub(crate) fn is_on_road(&self, bot: usize) -> bool {
        self.bots.cart[bot].heading.is_some()
    }

    /// Торговец и тот, кто ещё не вернулся из последнего рейса, покупают только там, где стоят.
    pub(crate) fn buys_on_the_spot(&self, bot: usize) -> bool {
        self.is_trader(bot) || self.bots.village[bot] != self.bots.home_village[bot]
    }

    /// Груз ли это, купленный для продажи.
    pub(crate) fn is_cargo(&self, good: Good, bot: usize) -> bool {
        self.bots.cart[bot].cargo == Some(good)
    }

    /// Делом ли занят бот, когда продаёт этот товар, или распродаёт остатки.
    pub(crate) fn is_trade_of(&self, good: Good, bot: usize) -> bool {
        self.own_trade(bot) == Some(good) || self.is_cargo(good, bot)
    }

    /// Груз, который торговец сейчас продаёт.
    pub(crate) fn cargo_on_sale(&self, bot: usize) -> Option<Good> {
        self.bots.cart[bot].cargo.filter(|_| !self.is_on_road(bot))
    }

    /// Что бот продаёт: торговец – свой груз, остальные – то, что делают.
    pub(crate) fn product(&self, bot: usize) -> Good {
        self.cargo_on_sale(bot).unwrap_or(self.bots.profession[bot])
    }

    /// Груз лежит дольше, чем обычно ждут покупателя: его распродают.
    pub(crate) fn is_cargo_stale(&self, bot: usize) -> bool {
        let cart = &self.bots.cart[bot];
        cart.cargo.is_some_and(|good| cart.days_on_sale >= self.stale_days(good))
    }

    /// Сколько товара бот рассчитывает продавать в день, если повезёт. Мастер – весь дневной выпуск.
    pub(crate) fn expected_sales(&self, bot: usize) -> f64 {
        if self.is_trader(bot) {
            let route = self.bots.cart[bot].route.filter(|_| self.cargo_on_sale(bot).is_some());
            return route.map_or(0.0, |route| route.daily_sales);
        }
        self.business_capacity(bot)
    }

    /// Доля дня, в которую торговец занят, и доля, в которую изнашивается повозка: она портится в дороге.
    pub(crate) fn trading_day(&self, bot: usize) -> (f64, f64) {
        let rides = self.is_on_road(bot);
        let busy = rides || self.bots.cart[bot].cargo.is_some();
        (f64::from(u8::from(busy)), f64::from(u8::from(rides)))
    }

    /// Груза стало меньше: то, что за него заплачено, вычитается из дохода.
    pub(crate) fn charge_cargo(&mut self, good: Good, bot: usize, qty: Qty) {
        if self.is_cargo(good, bot) {
            self.bots.income_today[bot] -= to_units(qty) * self.bots.cart[bot].unit_paid;
        }
    }

    /// Сколько дней ехать. Меньше дня рейс не бывает.
    pub(crate) fn travel_days(&self, from: usize, to: usize) -> u32 {
        (self.village_distance(from, to) / self.config.traders.speed).ceil().max(1.0) as u32
    }

    fn set_off(&mut self, bot: usize, to: usize) {
        let days = self.travel_days(self.village(bot), to);
        let cart = &mut self.bots.cart[bot];
        cart.heading = Some(to as u8);
        // Сегодняшний вечер не считается.
        cart.days_left = days + 1;
    }

    pub fn cart(&self, bot: usize) -> Option<CartView> {
        let cart = &self.bots.cart[bot];
        (self.bots.profession[bot] == Good::Trade || cart.heading.is_some()).then(|| CartView {
            cargo: cart.cargo,
            units: cart.cargo.map_or(0.0, |good| to_units(self.goods.shop(good, bot))),
            heading: cart.heading.map(usize::from),
            days_left: cart.days_left,
        })
    }

    /// Рейсы, которые закончились сегодня.
    pub fn finished_trips(&self) -> &[Trip] {
        &self.trips
    }
}

/// Выбор рейса.
impl World {
    /// Утро: торговцы с пустой повозкой выбирают рейс.
    pub(crate) fn plan_trips(&mut self, fair: &Fair) {
        if !self.config.switches.traders {
            return;
        }
        let is_free = |&bot: &usize| {
            let cart = &self.bots.cart[bot];
            self.is_trader(bot)
                && cart.heading.is_none()
                && cart.cargo.is_none()
                && cart.route.is_none()
                // Сначала распродаёт остатки прошлого дела: с ними в повозку ничего не положить.
                && !Good::ALL.into_iter().any(|good| self.has_goods(good, bot))
        };
        let free: Vec<usize> = (0..self.bots.len()).filter(is_free).collect();
        if free.is_empty() {
            return;
        }
        let counters: Vec<[Counter; Good::COUNT]> = (0..self.villages.count)
            .map(|village| {
                Good::ALL.map(|good| {
                    let sellers = fair.sellers_in(good, village);
                    let stock = sellers.iter().map(|&bot| self.goods.shop(good, bot)).sum();
                    Counter { sellers: sellers.len() as u32, stock }
                })
            })
            .collect();
        for bot in free {
            self.bots.cart[bot].route = self.best_route(bot, &counters);
        }
    }

    /// Село, где торговец стоит, и ещё несколько случайных.
    fn seen_villages(&self, bot: usize) -> Vec<usize> {
        let mut others: Vec<usize> =
            (0..self.villages.count).filter(|&village| village != self.village(bot)).collect();
        let mut rng = self.rng(bot, Purpose::TradeRoutes);
        let mut seen = vec![self.village(bot)];
        for _ in 0..(self.config.traders.villages_seen as usize).min(others.len()) {
            seen.push(others.swap_remove(rng.below(others.len())));
        }
        seen
    }

    fn best_route(&self, bot: usize, counters: &[[Counter; Good::COUNT]]) -> Option<Route> {
        let seen = self.seen_villages(bot);
        let mut best: Option<Route> = None;
        for good in Good::ALL.into_iter().filter(|&good| good.is_carried() && self.is_available(good)) {
            for &from in seen.iter().filter(|&&from| counters[from][good as usize].stock >= self.lot(good)) {
                for &to in seen.iter().filter(|&&to| to != from) {
                    let route = self.route(bot, good, (from, counters), to);
                    if route.profit_per_day > best.map_or(0.0, |best| best.profit_per_day) {
                        best = Some(route);
                    }
                }
            }
        }
        best
    }

    /// Чего торговец ждёт от рейса. Продажи села он делит поровну между всеми, кто там торгует, и берёт не больше,
    /// чем успеет продать, пока груз не залежится.
    fn route(
        &self,
        bot: usize,
        good: Good,
        (from, counters): (usize, &[[Counter; Good::COUNT]]),
        to: usize,
    ) -> Route {
        let i = good as usize;
        let daily_sales = self.villages.stalls[to][i].demand * self.share_of_sales(counters[to][i].sellers);
        let quality = self.usual_quality(good, from);
        let ask = self.fair_price_in(good, from, quality);
        let limits = [
            self.cart_room(bot) / self.config.traders.weight(good),
            self.stake(bot) as f64 / ask,
            to_units(counters[from][i].stock),
            daily_sales * f64::from(self.stale_days(good)),
        ];
        let qty = to_units(self.whole_lots(good, to_qty(limits.into_iter().fold(f64::INFINITY, f64::min))));
        let price = self.visitor_price(self.fair_price_in(good, to, 1.0), ask / quality);
        let here = self.village(bot);
        let approach = if here == from { 0 } else { self.travel_days(here, from) };
        let riding = f64::from(approach + self.travel_days(from, to));
        let profit = qty * (price * quality - ask) - self.wear_cost(bot, 1.0) * riding;
        let selling = if qty > 0.0 { (qty / daily_sales).max(1.0) } else { 1.0 };
        const LOADING: f64 = 1.0;
        Route {
            good,
            from: from as u8,
            to: to as u8,
            price,
            daily_sales,
            qty,
            profit_per_day: profit / (riding + LOADING + selling),
        }
    }

    /// Почём торговец выставит товар, за который заплатил `paid`, там, где он обычно стоит `local`: разницу он
    /// делит с покупателем. Дороже местных не просит никогда.
    fn visitor_price(&self, local: f64, paid: f64) -> f64 {
        if !self.config.switches.trader_discount {
            return local;
        }
        local.min(paid + self.config.traders.margin_share * (local - paid).max(0.0))
    }

    /// Какую часть местного спроса торговец надеется взять, если там уже столько продавцов. Самого дешёвого
    /// выбирает каждый, кто его увидел, а видит покупатель сразу нескольких.
    fn share_of_sales(&self, sellers: u32) -> f64 {
        let seen = if self.config.switches.trader_discount { self.config.market.offers } else { 1 };
        (f64::from(seen) / f64::from(sellers + 1)).min(1.0)
    }

    /// Сколько груза помещается в повозку. Голодный и больной грузит меньше.
    fn cart_room(&self, bot: usize) -> f64 {
        self.full_output(bot) * self.health(bot)
    }

    /// Больше этого на один рейс торговец не потратит.
    fn stake(&self, bot: usize) -> Money {
        self.budget(bot, self.config.traders.max_stake).max(0)
    }
}

/// Рейс.
impl World {
    /// Очередь торговца на рынке, когда для себя он уже всё купил: грузит повозку или едет за товаром.
    pub(crate) fn follow_route(&mut self, bot: usize, fair: &Fair) -> Result<(), SimError> {
        if !self.is_trader(bot) || self.bots.cart[bot].cargo.is_some() {
            return Ok(());
        }
        let Some(route) = self.bots.cart[bot].route else {
            return Ok(());
        };
        let (from, to) = (usize::from(route.from), usize::from(route.to));
        if self.village(bot) != from {
            self.set_off(bot, from);
        } else if self.load(bot, &route, fair)? {
            self.set_off(bot, to);
        } else {
            // Цены уже другие или всё раскупили: завтра выберет заново.
            self.bots.cart[bot].route = None;
        }
        Ok(())
    }

    /// Покупает груз по ценам продавцов, начиная с самых выгодных. Берёт только то, что вместе с дорогой окупится
    /// по увиденной цене.
    fn load(&mut self, bot: usize, route: &Route, fair: &Fair) -> Result<bool, SimError> {
        let good = route.good;
        let (from, to) = (usize::from(route.from), usize::from(route.to));
        let riding = f64::from(self.travel_days(from, to));
        let road = self.wear_cost(bot, 1.0) * riding / route.qty;
        // Во сколько раз вещь на месте дороже, чем здесь.
        let mut offers: Vec<(usize, f64)> = fair
            .sellers_in(good, from)
            .iter()
            .filter(|&&seller| seller != bot && self.has_goods(good, seller))
            .map(|&seller| {
                let value = route.price * self.goods.shop_quality(good, seller) - road;
                (seller, value / self.price(good, seller))
            })
            .filter(|&(_, gain)| gain > 1.0)
            .collect();
        offers.sort_by(|a, b| b.1.total_cmp(&a.1));
        let weight = self.config.traders.weight(good);
        let mut room = self.cart_room(bot) / weight;
        let mut wanted = route.daily_sales * f64::from(self.stale_days(good));
        let mut money = self.stake(bot);
        let (mut loaded, mut paid) = (0, 0);
        for (seller, _) in offers {
            let price = self.price(good, seller);
            let limit = room.min(wanted).min(money as f64 / price);
            let qty = self.whole_lots(good, (limit * UNIT as f64) as Qty).min(self.goods.shop(good, seller));
            let qty = self.whole_lots(good, qty);
            if qty == 0 {
                // Дешёвая вещь ещё может поместиться в остаток денег.
                continue;
            }
            let cost = ((price * to_units(qty)).ceil() as Money).min(money);
            self.receive(self.bots.accounts[bot], seller, good, qty, cost)?;
            let quality = self.goods.shop_quality(good, seller);
            self.goods.pass_on(good, seller, bot, qty)?;
            self.note_sale(good, seller, qty, cost, fair);
            let fifth = self.month.fifth_of(bot);
            self.resales.push(Purchase {
                good,
                buyer: bot,
                seller,
                qty,
                cost,
                quality,
                fifth,
                from: route.from,
                to: route.from,
                road: 0.0,
            });
            (loaded, paid, money) = (loaded + qty, paid + cost, money - cost);
            (room, wanted) = (room - to_units(qty), wanted - to_units(qty));
        }
        if loaded == 0 {
            return Ok(false);
        }
        let cart = &mut self.bots.cart[bot];
        cart.cargo = Some(good);
        cart.unit_paid = paid as f64 / to_units(loaded);
        cart.was_full = room < 1.0;
        cart.days_on_sale = 0;
        (cart.started_on, cart.loaded, cart.revenue) = (self.day, loaded, 0.0);
        // День погрузки – тоже работа.
        self.bots.labor[bot] = 1.0;
        Ok(true)
    }

    /// Выручка с груза.
    pub(crate) fn note_cargo_sale(&mut self, good: Good, bot: usize, value: f64) {
        if self.is_cargo(good, bot) {
            self.bots.cart[bot].revenue += value;
        }
    }

    /// Вечер: кто едет, проезжает ещё день, кто всё продал, освобождает повозку, а бывший торговец без товара
    /// возвращается домой.
    pub(crate) fn drive_carts(&mut self) {
        if !self.config.switches.traders {
            return;
        }
        for bot in 0..self.bots.len() {
            if self.is_on_road(bot) {
                self.bots.cart[bot].days_left -= 1;
                if self.bots.cart[bot].days_left == 0 {
                    self.arrive(bot);
                }
                continue;
            }
            if let Some(good) = self.bots.cart[bot].cargo {
                self.bots.cart[bot].days_on_sale += 1;
                if !self.has_goods(good, bot) {
                    self.finish_trip(bot, false);
                }
            }
            let is_away = self.bots.village[bot] != self.bots.home_village[bot];
            if is_away
                && self.bots.profession[bot] != Good::Trade
                && !Good::ALL.into_iter().any(|good| self.has_goods(good, bot))
            {
                self.set_off(bot, self.home_village(bot));
                self.bots.cart[bot].days_left -= 1;
            }
        }
    }

    /// Приехал: груз выставляет чуть дешевле местных, а остатки прошлого дела – по местной цене.
    fn arrive(&mut self, bot: usize) {
        let to = self.bots.cart[bot].heading.take().expect("бот был в дороге");
        self.bots.village[bot] = to;
        for good in Good::ALL.into_iter().filter(|good| good.is_carried()) {
            if self.has_goods(good, bot) {
                let quality = self.goods.shop_quality(good, bot);
                let local = self.fair_price_in(good, usize::from(to), quality);
                let price = if self.is_cargo(good, bot) {
                    self.visitor_price(local, self.bots.cart[bot].unit_paid)
                } else {
                    local
                };
                self.bots.price[good as usize][bot] = price;
                self.bots.unsold_days[good as usize][bot] = 0;
            }
        }
        self.bots.price_search[bot] = PriceSearch::default();
    }

    fn finish_trip(&mut self, bot: usize, abandoned: bool) {
        let cart = &mut self.bots.cart[bot];
        let (Some(good), Some(route)) = (cart.cargo.take(), cart.route.take()) else {
            return;
        };
        self.trips.push(Trip {
            trader: bot,
            good,
            from: usize::from(route.from),
            to: usize::from(route.to),
            days: self.day - cart.started_on,
            qty: cart.loaded,
            paid: to_units(cart.loaded) * cart.unit_paid,
            revenue: cart.revenue,
            abandoned,
        });
    }

    /// Бот больше не торговец. Груз остаётся у него на полке, но теперь это просто остатки.
    pub(crate) fn give_up_trade(&mut self, bot: usize) {
        self.finish_trip(bot, true);
        let cart = &mut self.bots.cart[bot];
        cart.route = None;
        (cart.was_full, cart.written_off) = (false, 0.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DAYS_PER_YEAR;
    use crate::config::village_config;
    use crate::goods::Goods;
    use crate::villages::Stall;

    const CLOTHES: usize = Good::Clothes as usize;
    const TRADER: usize = 0;

    /// Четыре села. В первом стоит торговец и портной с одеждой, одежду покупают и там, и во втором, а в двух
    /// последних о ней не знают. `price` – почём она во втором селе, в первом – 1000.
    fn world_with_trader(price: f64) -> World {
        let mut config = village_config();
        config.switches.land = false;
        config.population = 64;
        config.villages.per_side = 2;
        config.initial_money.deviation = 0;
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.day = 1;
        world.bots.profession[TRADER] = Good::Trade;
        world.bots.training_left[TRADER] = 0;
        world.goods.produce(Good::Clothes, 1, 100 * UNIT).unwrap();
        world.bots.price[CLOTHES][1] = 1000.0;
        for (village, price) in [(0, 1000.0), (1, price)] {
            world.villages.stalls[village][CLOTHES] = Stall { price, quality: 1.0, sold_on: 1, demand: 5.0 };
        }
        world.market_price[CLOTHES] = 1.0;
        world
    }

    fn plan(world: &mut World) -> Fair {
        let fair = world.open_fair();
        world.plan_trips(&fair);
        fair
    }

    /// Торговец нагрузился и уехал.
    fn on_the_way() -> World {
        let mut world = world_with_trader(3000.0);
        let fair = plan(&mut world);
        world.follow_route(TRADER, &fair).unwrap();
        world
    }

    #[test]
    fn goods_are_carried_to_where_they_cost_more() {
        let mut world = world_with_trader(3000.0);
        plan(&mut world);
        let route = world.bots.cart[TRADER].route.expect("рейс выгоден");
        assert_eq!((route.good, route.from, route.to), (Good::Clothes, 0, 1));
        assert!(route.qty > 0.0 && route.profit_per_day > 0.0);
    }

    #[test]
    fn nobody_rides_between_equal_prices() {
        let mut world = world_with_trader(1000.0);
        plan(&mut world);
        assert_eq!(world.bots.cart[TRADER].route, None);
    }

    /// Груз в пути – товар торговца, он входит в сверку, но не продаётся. Закупка – не покупка для себя.
    #[test]
    fn cargo_on_the_road_belongs_to_the_trader() {
        let world = on_the_way();
        let cargo = world.goods.shop(Good::Clothes, TRADER);
        assert!(cargo > 0);
        assert_eq!(cargo + world.goods.shop(Good::Clothes, 1), 100 * UNIT);
        assert!(world.is_on_road(TRADER) && !world.has_goods(Good::Clothes, TRADER));
        assert!(world.purchases.is_empty() && world.sales_today[CLOTHES].qty == 0);
        assert_eq!(world.resales.iter().map(|purchase| purchase.qty).sum::<Qty>(), cargo);
        let paid: Money = world.resales.iter().map(|purchase| purchase.cost).sum();
        assert_eq!(world.bots.income_today[1], paid as f64, "портному всё равно, кто купил");
        assert_eq!(world.bots.income_today[TRADER], 0.0, "расход станет расходом, когда груз продастся");
        world.goods.verify().unwrap();
        world.ledger.verify().unwrap();
    }

    /// До соседнего села день пути: утром через день груз уже на прилавке, посередине между ценой закупки
    /// и местной.
    #[test]
    fn the_cart_arrives_and_undercuts_the_locals() {
        let mut world = on_the_way();
        world.drive_carts();
        assert_eq!(world.cart(TRADER).unwrap().days_left, 1);
        world.drive_carts();
        assert_eq!(world.village(TRADER), 1);
        assert_eq!(world.price(Good::Clothes, TRADER), 2000.0);
        assert!(world.has_goods(Good::Clothes, TRADER));
        // Продал одну вещь: доход – разница, а не вся выручка.
        let buyer = (0..64).find(|&bot| world.home_village(bot) == 1).unwrap();
        world.bots.income_today[TRADER] = 0.0;
        let fair = world.open_fair();
        world.goods.hand_over(Good::Clothes, TRADER, buyer, UNIT).unwrap();
        world.note_sale(Good::Clothes, TRADER, UNIT, 2000, &fair);
        assert!((world.bots.income_today[TRADER] - 1000.0).abs() < 1.0);
    }

    /// Без правила цены торговец просит столько же, сколько местные, и ждёт только равной доли покупателей.
    #[test]
    fn without_the_discount_the_trader_is_one_of_many() {
        let mut world = on_the_way();
        assert_eq!(world.share_of_sales(1), 1.0, "самого дешёвого берёт каждый, кто его увидел");
        assert_eq!(world.share_of_sales(9), 0.5, "увидят его пять покупателей из десяти");
        world.config.switches.trader_discount = false;
        assert_eq!((world.share_of_sales(1), world.share_of_sales(9)), (0.5, 0.1));
        world.drive_carts();
        world.drive_carts();
        assert_eq!(world.price(Good::Clothes, TRADER), 3000.0);
    }

    /// Пока торговец ехал, цена в селе могла упасть ниже закупочной. Дороже местной он не просит.
    #[test]
    fn the_visitor_never_asks_more_than_the_locals() {
        let world = world_with_trader(3000.0);
        assert_eq!(world.visitor_price(3000.0, 1000.0), 2000.0);
        assert_eq!(world.visitor_price(800.0, 1000.0), 800.0);
    }

    /// Приезжего с грузом встречают так же часто, как самого известного местного портного.
    #[test]
    fn everybody_notices_the_cart() {
        let mut world = on_the_way();
        world.drive_carts();
        world.drive_carts();
        let locals: Vec<usize> = (1..64).filter(|&bot| world.home_village(bot) == 1).take(2).collect();
        world.bots.reach.fill(20.0);
        for (&local, reach) in locals.iter().zip([300.0, 50.0]) {
            world.goods.produce(Good::Clothes, local, UNIT).unwrap();
            world.bots.reach[local] = reach;
        }
        let fame = world.open_fair().fame;
        assert_eq!((fame[TRADER], fame[locals[0]], fame[locals[1]]), (300, 300, 50));
        // Прилавки чужой фирмы приезжему не помогают.
        world.bots.firm[locals[0]] = Some(crate::firms::Firm { workers: vec![60, 61], ..Default::default() });
        let fame = world.open_fair().fame;
        assert_eq!((fame[TRADER], fame[locals[0]]), (300, 900));
        world.bots.firm[locals[0]] = None;
        world.bots.reach[TRADER] = 400.0;
        assert_eq!(world.open_fair().fame[TRADER], 400, "свою известность он не теряет");
        world.bots.reach[TRADER] = 20.0;
        world.config.switches.trader_fame = false;
        assert_eq!(world.open_fair().fame[TRADER], 20);
    }

    /// Торговец передумал в дороге: груз доедет вместе с ним, распродастся, а сам он вернётся домой.
    #[test]
    fn cargo_survives_a_change_of_profession() {
        let mut world = on_the_way();
        let cargo = world.goods.shop(Good::Clothes, TRADER);
        world.change_profession(TRADER, Good::Food).unwrap();
        assert_eq!(world.goods.shop(Good::Clothes, TRADER), cargo);
        assert!(world.trips.len() == 1 && world.trips[0].abandoned);
        world.drive_carts();
        world.drive_carts();
        assert_eq!(world.village(TRADER), 1);
        assert!(world.has_goods(Good::Clothes, TRADER) && !world.is_trade_of(Good::Clothes, TRADER));
        world.drive_carts();
        assert!(!world.is_on_road(TRADER), "сначала распродаёт остатки");
        world.goods.hand_over(Good::Clothes, TRADER, 2, cargo).unwrap();
        world.drive_carts();
        world.drive_carts();
        assert_eq!(world.village(TRADER), world.home_village(TRADER));
        world.goods.verify().unwrap();
    }

    /// Дешевле, чем купил, торговец продаёт, только когда груз залежался.
    #[test]
    fn stale_cargo_is_sold_at_a_loss() {
        let mut world = on_the_way();
        world.drive_carts();
        world.drive_carts();
        let paid = world.bots.cart[TRADER].unit_paid;
        world.bots.price[CLOTHES][TRADER] = paid;
        let earnings = world.earnings();
        assert_eq!(world.allowed_price(TRADER, paid / 2.0, &earnings), paid);
        world.update_prices(&earnings).unwrap();
        assert!(world.price(Good::Clothes, TRADER) >= paid);
        world.bots.cart[TRADER].days_on_sale = world.stale_days(Good::Clothes);
        world.update_prices(&earnings).unwrap();
        assert!(world.price(Good::Clothes, TRADER) < paid);
    }

    /// Два вида сёл: в одних земля для одежды хороша, в других плоха. Торговцы об общей цене не думают,
    /// но с ними цены в сёлах ближе, чем без них.
    #[test]
    fn traders_bring_prices_together() {
        let spread = |traders: bool| {
            let mut total = 0.0;
            for seed in 1..4 {
                let mut config = village_config();
                (config.seed, config.switches.traders) = (seed, traders);
                config.goods.food.initial_share = 0.5;
                config.goods.clothes.initial_share = 0.3;
                config.goods.tools.initial_share = 0.1;
                config.goods.trade.initial_share = if traders { 0.1 } else { 0.0 };
                if !traders {
                    config.goods.food.initial_share = 0.6;
                }
                // Кем быть, решено заранее: важно, что меняет сама перевозка.
                config.switches.career_change = false;
                let mut world = World::new(config).unwrap();
                for (village, land) in world.villages.land.iter_mut().enumerate() {
                    *land = [1.0; Good::COUNT];
                    land[CLOTHES] = if village % 2 == 0 { 2.0 } else { 0.5 };
                }
                for _ in 0..DAYS_PER_YEAR {
                    world.step().unwrap();
                }
                let prices = || world.villages.stalls.iter().map(|stalls| stalls[CLOTHES].price);
                let mean = prices().sum::<f64>() / prices().count() as f64;
                total += prices().map(|price| (price / mean - 1.0).abs()).sum::<f64>();
            }
            total / 3.0
        };
        let (with, without) = (spread(true), spread(false));
        assert!(with < without, "разброс цен с торговцами {with}, без них {without}");
    }
}
