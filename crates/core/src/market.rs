//! Рынок: покупатель видит несколько случайных продавцов и берёт самое дешёвое (раздел 6 описания).

use std::cell::Cell;

use crate::choice::{Appetite, Shopper};
use crate::goods::{Qty, UNIT, to_units, total_units};
use crate::growth::Crowd;
use crate::rng::{Purpose, Rng};
use crate::{Good, Money, SimError, World};

/// Продажи одного товара.
#[derive(Clone, Copy, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Sales {
    // Сумма по всем ботам и дням месяца может не поместиться в 64 бита.
    pub qty: i128,
    pub revenue: i128,
}

impl Sales {
    /// Средняя цена единицы. `None` – продаж не было.
    pub fn average_price(self) -> Option<f64> {
        (self.qty > 0).then(|| self.revenue as f64 / total_units(self.qty))
    }
}

/// Предложение на прилавке перед текущим покупателем. Пока он выбирает, цена, качество и дорога не меняются,
/// поэтому их записывают один раз.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Offer {
    pub seller: usize,
    /// Сколько просит продавец, без дороги.
    pub price: f64,
    pub quality: f64,
    /// Какую часть дня займёт дорога и во что она обойдётся покупателю.
    pub road: f64,
    pub toll: f64,
}

impl Offer {
    /// Во что обойдётся единица, если вся дорога ложится на `units` единиц.
    pub fn full_price(&self, good: Good, units: f64) -> f64 {
        if self.road == 0.0 {
            return self.price;
        }
        self.price * World::with_road(good, self.road) + self.toll / units
    }
}

/// Продавцы одного товара, которых ещё можно встретить.
#[derive(Default)]
struct Row {
    sellers: Vec<usize>,
    /// Те же продавцы с охватом. Пусто, если правило об охвате выключено.
    crowd: Crowd,
}

/// Сколько раз за день покупатели встретили продавцов одного товара. Нужно только для отчётов.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meetings {
    pub all: u64,
    /// Из них там, где покупатель обошёл всех, кого мог: известность тут ничего не меняет.
    pub unavoidable: u64,
    /// То же, если встретили фирму с работниками.
    pub firms: u64,
    pub unavoidable_firms: u64,
}

/// Торговый день: кто продаёт и что видит текущий покупатель.
pub(crate) struct Fair {
    /// Утренние продавцы всего мира.
    sellers: [Vec<usize>; Good::COUNT],
    /// Они же в очереди. Её расставляют, когда в неё впервые заглянут: за едой в чужие сёла почти не ездят.
    world: [Option<Row>; Good::COUNT],
    /// Очереди сёл, где продавцов много. Если расстояния выключены, сёл здесь нет.
    villages: Vec<[Row; Good::COUNT]>,
    /// Утренние продавцы сёл: из этих списков никого не вычёркивают.
    morning: Vec<[Vec<usize>; Good::COUNT]>,
    /// Насколько часто встречают каждого бота, если он продаёт.
    pub fame: Vec<u64>,
    /// Предложения для текущего покупателя, от дешёвых к дорогим.
    offers: [Vec<Offer>; Good::COUNT],
    /// Предложения с выгодой от каждого. Место для расчёта, чтобы не заводить его заново у каждого прилавка.
    pub ranked: Vec<(Offer, f64)>,
    /// Цены предложений в том порядке, в котором они встретились.
    prices: Vec<f64>,
    met: Vec<usize>,
    /// Те же продавцы с ценами, в том же порядке.
    seen_offers: Vec<Offer>,
    /// Номер последнего поиска, в котором встретился продавец: так повторы видны сразу.
    seen: Vec<u32>,
    searches: u32,
    /// Лучшее на рынке утром: цены по возрастанию и качество, которого дешевле не найти.
    best: [Vec<(f64, f64)>; Good::COUNT],
    /// То же в каждом селе.
    local_best: Vec<[Vec<(f64, f64)>; Good::COUNT]>,
    /// Сколько продавцов уже всё распродали, но ещё не вычеркнуты из очереди.
    sold_out: [Cell<u32>; Good::COUNT],
    /// У кого есть работники.
    has_staff: Vec<bool>,
    meetings: [Meetings; Good::COUNT],
    /// Артисты, которые собирают концерты, и сколько дней до следующего. 0 – сегодня.
    pub concerts: Vec<(usize, u32)>,
}

impl Fair {
    pub fn offers_mut(&mut self, good: Good) -> &mut Vec<Offer> {
        &mut self.offers[good as usize]
    }

    /// Кто утром продавал товар в селе, даже если уже всё распродал.
    pub fn sellers_in(&self, good: Good, village: usize) -> &[usize] {
        self.morning.get(village).map_or(&[], |goods| &goods[good as usize])
    }

    /// Новый покупатель ещё никого не видел. Его самого считаем уже встреченным.
    fn start_search(&mut self, buyer: usize) {
        self.met.clear();
        self.searches += 1;
        self.seen[buyer] = self.searches;
    }

    pub fn cheapest(&self, good: Good) -> f64 {
        lowest_price(&self.best[good as usize])
    }

    pub fn cheapest_in(&self, good: Good, village: usize) -> f64 {
        self.local_best.get(village).map_or(f64::INFINITY, |goods| lowest_price(&goods[good as usize]))
    }

    /// Записывает встречи после `start` прежних. `is_unavoidable` – обошёл ли покупатель всех.
    fn note_meetings(&mut self, good: Good, start: usize, is_unavoidable: bool) {
        let met = self.met.len() - start;
        let firms = self.met[start..].iter().filter(|&&seller| self.has_staff[seller]).count();
        let (met, firms) = (met as u64, firms as u64);
        let meetings = &mut self.meetings[good as usize];
        (meetings.all, meetings.firms) = (meetings.all + met, meetings.firms + firms);
        if is_unavoidable {
            meetings.unavoidable += met;
            meetings.unavoidable_firms += firms;
        }
    }

    /// После каждой продажи: осталось ли у продавца что продать.
    pub fn note_sold_out(&self, good: Good, is_sold_out: bool) {
        let count = &self.sold_out[good as usize];
        count.set(count.get() + u32::from(is_sold_out));
    }

    /// Все ли в очереди ещё торгуют. Тогда поиск никого не вычёркивает, и лишний можно пропустить.
    pub fn is_fresh(&self, good: Good) -> bool {
        self.sold_out[good as usize].get() == 0
    }
}

/// Оставляет от дешёвых к дорогим только те предложения, лучше которых за эту цену нет.
fn only_best(mut offers: Vec<(f64, f64)>) -> Vec<(f64, f64)> {
    offers.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    let mut best = 0.0;
    offers.retain(|&(_, quality)| {
        let is_best = quality > best;
        best = quality.max(best);
        is_best
    });
    offers
}

fn lowest_price(best: &[(f64, f64)]) -> f64 {
    best.first().map_or(f64::INFINITY, |&(price, _)| price)
}

/// Одна покупка у другого бота.
#[derive(Clone, Copy, Debug)]
pub struct Purchase {
    pub good: Good,
    pub buyer: usize,
    pub seller: usize,
    pub qty: Qty,
    pub cost: Money,
    pub quality: f64,
    /// Пятая часть ботов по деньгам на начало месяца, к которой относится покупатель: 0 – беднейшие.
    pub fifth: u8,
    /// Из какого села товар и куда он попал.
    pub from: u8,
    pub to: u8,
    /// Какую часть дня заняла дорога. У нанятого – на каждый день работы.
    pub road: f64,
}

impl World {
    /// Кого и сколько раз сегодня встретили покупатели, по порядку `Good::ALL`.
    pub fn meetings(&self) -> &[Meetings; Good::COUNT] {
        &self.meetings
    }

    pub(crate) fn trade(&mut self) -> Result<(), SimError> {
        self.sales_today = Default::default();
        self.purchases.clear();
        self.resales.clear();
        self.bots.sold_today.iter_mut().for_each(|sold| sold.fill(false));
        let mut fair = self.open_fair();
        self.plan_trips(&fair);
        for buyer in self.buyer_order() {
            // В дороге ничего не купить.
            if self.is_on_road(buyer) {
                continue;
            }
            let mut rng = self.rng(buyer, Purpose::Offers);
            self.go_shopping(buyer, &mut fair, &mut rng)?;
            self.follow_route(buyer, &fair)?;
        }
        self.meetings = fair.meetings;
        if self.config.switches.distance {
            self.update_stalls();
        }
        for good in Good::ALL {
            if let Some(price) = self.sold_price(good) {
                self.market_price[good as usize] = price;
                self.market_quality[good as usize] = self.sold_quality(good);
            }
        }
        Ok(())
    }

    /// Средняя цена проданного сегодня. Время мастера в дороге оплачено по той же цене, что и работа.
    fn sold_price(&self, good: Good) -> Option<f64> {
        let sales = self.sales_today[good as usize];
        if !self.config.switches.distance || !good.is_hired() || sales.qty == 0 {
            return sales.average_price();
        }
        let sold = self.purchases.iter().filter(|purchase| purchase.good == good);
        let time: f64 = sold.map(|sold| to_units(sold.qty) * Self::with_road(good, sold.road)).sum();
        Some(sales.revenue as f64 / time)
    }

    /// Среднее качество проданного сегодня.
    fn sold_quality(&self, good: Good) -> f64 {
        if !self.is_judged_by_quality(good) {
            return 1.0;
        }
        let sold = self.purchases.iter().filter(|purchase| purchase.good == good);
        let (qty, quality) = sold.fold((0.0, 0.0), |(qty, quality), purchase| {
            let units = to_units(purchase.qty);
            (qty + units, quality + units * purchase.quality)
        });
        quality / qty
    }

    pub(crate) fn open_fair(&self) -> Fair {
        let sellers = |good| {
            let lot = self.lot(good);
            let stocked = self.goods.shops(good).iter().enumerate().filter(|&(_, &stock)| stock >= lot);
            stocked.map(|(bot, _)| bot).filter(|&bot| !self.is_on_road(bot)).collect()
        };
        let sellers: [Vec<usize>; Good::COUNT] = Good::ALL.map(sellers);
        let mut morning: Vec<[Vec<usize>; Good::COUNT]> = Vec::new();
        if self.config.switches.distance {
            morning.resize(self.villages.count, Default::default());
            for (good, sellers) in sellers.iter().enumerate() {
                for &seller in sellers {
                    morning[self.village(seller)][good].push(seller);
                }
            }
        }
        let best_of = |sellers: &[Vec<usize>; Good::COUNT]| {
            Good::ALL.map(|good| self.best_offers(good, &sellers[good as usize]))
        };
        let local_best: Vec<_> = morning.iter().map(best_of).collect();
        let best = if self.config.switches.distance {
            // Лучшее в мире – лучшее из лучшего в сёлах.
            Good::ALL.map(|good| {
                only_best(local_best.iter().flat_map(|goods| &goods[good as usize]).copied().collect())
            })
        } else {
            best_of(&sellers)
        };
        let fame = self.fame(&morning);
        // Немногих соседей обходят без жребия, для них хватает утреннего списка.
        let village_row = |sellers: &Vec<usize>| {
            if self.are_few(sellers) { Row::default() } else { self.row(sellers, &fame) }
        };
        let villages = morning.iter().map(|goods| goods.each_ref().map(village_row)).collect();
        let concerts = if self.config.switches.concerts {
            let artists = self.masters_of(Good::Shows).into_iter();
            let rare = artists.filter(|&artist| self.bots.show_every[artist] > 1);
            rare.map(|artist| (artist, self.days_to_show(artist))).collect()
        } else {
            Vec::new()
        };
        Fair {
            sellers,
            world: Default::default(),
            villages,
            morning,
            fame,
            offers: Default::default(),
            ranked: Vec::new(),
            prices: Vec::new(),
            met: Vec::new(),
            seen_offers: Vec::new(),
            seen: vec![0; self.bots.len()],
            searches: 0,
            best,
            local_best,
            sold_out: Default::default(),
            has_staff: (0..self.bots.len()).map(|bot| !self.staff(bot).is_empty()).collect(),
            meetings: Default::default(),
            concerts,
        }
    }

    fn best_offers(&self, good: Good, sellers: &[usize]) -> Vec<(f64, f64)> {
        // Где заранее не смотрят, хорошо ли искать, хватает самой низкой цены.
        if good == Good::Food || (good == Good::Clothes && !self.config.switches.distance) {
            return Vec::new();
        }
        let offers = sellers.iter().map(|&bot| (self.price(good, bot), self.goods.shop_quality(good, bot)));
        only_best(offers.collect())
    }

    fn row(&self, sellers: &[usize], fame: &[u64]) -> Row {
        Row { crowd: self.crowd(sellers, fame), sellers: sellers.to_vec() }
    }

    /// Есть ли сегодня на всём рынке хоть одна вещь, которую боту стоит купить. Если нет, искать незачем.
    pub(crate) fn may_find(&self, good: Good, shopper: &Shopper, appetite: &Appetite, fair: &Fair) -> bool {
        // `raise` и `toll` – во сколько раз и на сколько чужое дороже из-за дороги.
        let finds = |best: &[(f64, f64)], raise: f64, toll: f64| {
            best.iter().take_while(|&&(price, _)| price * raise <= shopper.limit).any(|&(price, quality)| {
                appetite.accepts(quality) && self.worth_of(appetite, quality) > price * raise + toll
            })
        };
        let best = &fair.best[good as usize];
        if !self.config.switches.distance {
            return finds(best, 1.0, 0.0);
        }
        let road = self.shortest_road();
        finds(&fair.local_best[self.market_of(good, shopper.bot)][good as usize], 1.0, 0.0)
            || (!self.buys_on_the_spot(shopper.bot)
                && finds(best, Self::with_road(good, road), self.toll(good, shopper.bot, road)))
    }

    /// Каждый день новый порядок, иначе у первых по списку было бы постоянное преимущество.
    fn buyer_order(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.bots.len()).collect();
        let mut rng = self.rng(0, Purpose::MarketOrder);
        for i in (1..order.len()).rev() {
            order.swap(i, rng.below(i + 1));
        }
        order
    }

    pub(crate) fn price(&self, good: Good, seller: usize) -> f64 {
        self.bots.price[good as usize][seller]
    }

    /// Есть ли у бота что продать. Начатая вещь не продаётся, а в дороге не продаётся ничего.
    pub(crate) fn has_goods(&self, good: Good, bot: usize) -> bool {
        self.goods.shop(good, bot) >= self.lot(good) && !self.is_on_road(bot)
    }

    /// Случайные продавцы, от дешёвых к дорогим. При равной цене порядок остаётся случайным.
    /// Продавцов с большим охватом покупатель встречает чаще.
    /// Возвращает лучшую цену, а без предложений или при своём товаре – рыночную.
    pub(crate) fn find_offers(&self, good: Good, buyer: usize, fair: &mut Fair, rng: &mut Rng) -> f64 {
        if self.config.switches.distance {
            return self.find_offers_nearby(good, buyer, fair, rng);
        }
        let own = self.has_goods(good, buyer);
        fair.start_search(buyer);
        // У еды и одежды случайность общая: число бросков за едой меняет, каких портных увидит бот.
        let may_stop_early = !matches!(good, Good::Food | Good::Clothes);
        let (row, sold_out) = (&mut fair.world[good as usize], &fair.sold_out[good as usize]);
        let row = row.get_or_insert_with(|| self.row(&fair.sellers[good as usize], &fair.fame));
        let gone = self.meet(
            good,
            row,
            (&mut fair.met, &mut fair.seen),
            fair.searches,
            may_stop_early.then_some(own),
            rng,
        );
        sold_out.set(sold_out.get() - gone);
        let is_unavoidable = self.is_everyone_met(row, own);
        fair.note_meetings(good, 0, is_unavoidable);
        self.lay_out(good, buyer, fair, 1.0);
        match fair.offers[good as usize].first() {
            Some(cheapest) if !own => cheapest.price,
            _ => self.market_price[good as usize],
        }
    }

    /// Покупатель встречает случайных продавцов, пока не наберёт предложений. Распроданных вычёркивает
    /// и возвращает, сколько их было. `own` – продаёт ли этот товар он сам; `None` – не останавливаться раньше
    /// времени, даже если встретить больше некого.
    fn meet(
        &self,
        good: Good,
        row: &mut Row,
        (met, seen): (&mut Vec<usize>, &mut [u32]),
        search: u32,
        own: Option<bool>,
        rng: &mut Rng,
    ) -> u32 {
        let Row { sellers, crowd } = row;
        let by_reach = self.config.switches.reach;
        let limit = self.config.market.offers as usize;
        let (lot, stock) = (self.lot(good), self.goods.shops(good));
        let mut present = if by_reach { crowd.present() } else { sellers.len() };
        let mut total = crowd.total();
        let mut gone = 0;
        // Повторы, распроданные и сам покупатель расходуют попытки, поэтому берём их с запасом.
        for _ in 0..limit * 4 {
            let nobody = if by_reach { total == 0 } else { sellers.is_empty() };
            if nobody || met.len() == limit {
                break;
            }
            if own.is_some_and(|own| met.len() + usize::from(own) == present) {
                // Больше встретить некого.
                break;
            }
            let pick = if by_reach { crowd.pick(rng.below_u64(total)) } else { rng.below(sellers.len()) };
            let seller = sellers[pick];
            if stock[seller] < lot {
                gone += 1;
                if by_reach {
                    crowd.remove(pick);
                    (present, total) = (crowd.present(), crowd.total());
                } else {
                    sellers.swap_remove(pick);
                    present = sellers.len();
                }
            } else if seen[seller] != search {
                seen[seller] = search;
                met.push(seller);
            }
        }
        gone
    }

    fn are_few(&self, sellers: &[usize]) -> bool {
        sellers.len() <= 2 * self.config.market.offers as usize
    }

    /// Хватило ли покупателю терпения на всех, кто ещё торгует.
    fn is_everyone_met(&self, row: &Row, own: bool) -> bool {
        let present = if self.config.switches.reach { row.crowd.present() } else { row.sellers.len() };
        present <= self.config.market.offers as usize + usize::from(own)
    }

    /// То же, когда продавцов немного: бросать жребий, пока не встретятся разные, было бы долго. Возвращает,
    /// обошёл ли покупатель всех.
    fn meet_neighbours(
        &self,
        good: Good,
        (sellers, fame): (&[usize], &[u64]),
        met: &mut Vec<usize>,
        buyer: usize,
        rng: &mut Rng,
    ) -> bool {
        let (lot, stock) = (self.lot(good), self.goods.shops(good));
        let limit = self.config.market.offers as usize;
        met.extend(sellers.iter().copied().filter(|&seller| stock[seller] >= lot && seller != buyer));
        let is_unavoidable = met.len() <= limit;
        let by_reach = self.config.switches.reach && !is_unavoidable;
        let reach = |bot: usize| if by_reach { fame[bot] } else { 1 };
        let mut total: u64 = met.iter().map(|&bot| reach(bot)).sum();
        // Порядок тоже случайный: при равной цене первым берут того, кто встретился раньше.
        for place in 0..limit.min(met.len()) {
            let mut ticket = rng.below_u64(total);
            let mut pick = place;
            while ticket >= reach(met[pick]) {
                ticket -= reach(met[pick]);
                pick += 1;
            }
            met.swap(place, pick);
            total -= reach(met[place]);
        }
        met.truncate(limit);
        is_unavoidable
    }

    /// То же, когда есть сёла: сначала покупатель спрашивает у своих, а если их меньше, чем он готов обойти,
    /// добирает продавцов со всего мира. Сравнивает цены вместе с дорогой и возвращает лучшую из них.
    fn find_offers_nearby(&self, good: Good, buyer: usize, fair: &mut Fair, rng: &mut Rng) -> f64 {
        fair.start_search(buyer);
        let i = good as usize;
        let here = self.market_of(good, buyer);
        let own = self.has_goods(good, buyer);
        let Fair { villages, morning, fame, met, seen, searches, .. } = &mut *fair;
        let neighbours = &morning[here][i];
        let is_unavoidable = if self.are_few(neighbours) {
            let is_unavoidable = self.meet_neighbours(good, (neighbours, fame), met, buyer, rng);
            met.iter().for_each(|&seller| seen[seller] = *searches);
            is_unavoidable
        } else {
            self.meet(good, &mut villages[here][i], (met, seen), *searches, Some(own), rng);
            self.is_everyone_met(&villages[here][i], own)
        };
        fair.note_meetings(good, 0, is_unavoidable);
        let may_go = !self.buys_on_the_spot(buyer) && (good != Good::Food || self.lacks_food(buyer));
        let near = fair.met.len();
        if near < self.config.market.offers as usize && may_go {
            let Fair { sellers, world, fame, met, seen, searches, .. } = &mut *fair;
            let row = world[i].get_or_insert_with(|| self.row(&sellers[i], fame));
            let gone = self.meet(good, row, (met, seen), *searches, Some(own), rng);
            let is_unavoidable = self.is_everyone_met(row, own);
            let sold_out = &fair.sold_out[i];
            sold_out.set(sold_out.get() - gone);
            fair.note_meetings(good, near, is_unavoidable);
        }
        // За едой ездят один раз и сразу за всей нужной.
        let units = if good == Good::Food { to_units(self.wanted(good, buyer)).max(0.001) } else { 1.0 };
        self.lay_out(good, buyer, fair, units);
        match fair.offers[i].first() {
            Some(cheapest) if !own => cheapest.full_price(good, units),
            _ => self.local_price(good, buyer),
        }
    }

    /// Раскладывает встреченных от дешёвых к дорогим. Дорогу делят на `units` единиц.
    fn lay_out(&self, good: Good, buyer: usize, fair: &mut Fair, units: f64) {
        let here = self.market_of(good, buyer);
        let (asked, quality) = (&self.bots.price[good as usize], self.goods.shop_qualities(good));
        fair.seen_offers.clear();
        fair.seen_offers.extend(fair.met.iter().map(|&seller| {
            // Большинство продавцов – свои, дорогу к ним считать незачем.
            let is_near = !self.config.switches.distance || self.village(seller) == here;
            let road = if is_near { 0.0 } else { self.road_between(self.village(seller), here) };
            let toll = self.toll(good, buyer, road);
            Offer { seller, price: asked[seller], quality: quality[seller], road, toll }
        }));
        fair.prices.clear();
        fair.prices.extend(fair.seen_offers.iter().map(|offer| offer.full_price(good, units)));
        sort_by_price(&fair.seen_offers, &fair.prices, &mut fair.offers[good as usize]);
    }

    /// Предложение одного продавца.
    pub(crate) fn offer(&self, good: Good, buyer: usize, seller: usize) -> Offer {
        let road = self.road(good, buyer, seller);
        let (price, quality) = (self.price(good, seller), self.goods.shop_quality(good, seller));
        Offer { seller, price, quality, road, toll: self.toll(good, buyer, road) }
    }

    /// Покупает у самых дешёвых, пока хватает бюджета и товара. Возвращает потраченную сумму.
    /// Там, где важно качество, первыми идут самые выгодные, и берут столько, сколько стоит своих денег.
    pub(crate) fn buy(
        &mut self,
        good: Good,
        buyer: usize,
        mut wanted: Qty,
        budget: Money,
        fair: &Fair,
        shopper: Option<&Shopper>,
    ) -> Result<Money, SimError> {
        let mut left = budget;
        let mut was_far = false;
        // После покупки бот хочет уже другого, а пока он только смотрит, оценка прежняя.
        let mut appetite = None;
        for offer in &fair.offers[good as usize] {
            let &Offer { seller, quality, road, .. } = offer;
            let price = offer.price * Self::with_road(good, road);
            if let (Some(shopper), None) = (shopper, &appetite) {
                appetite = Some(self.appetite(good, shopper));
            }
            let travels = road > 0.0 && !good.is_hired();
            if travels && (was_far || !self.is_worth_the_road(good, buyer, offer, appetite.as_ref())) {
                continue;
            }
            let affordable = (left as f64 * UNIT as f64 / price) as Qty;
            if let Some(appetite) = &appetite {
                wanted = wanted.min(self.worth_taking_with(good, appetite, quality, price));
            }
            let mut stock = self.goods.shop(good, seller);
            if good.is_hired() && road > 0.0 {
                // Часть своего времени мастер проведёт в дороге.
                stock = (stock as f64 / Self::with_road(good, road)) as Qty;
            }
            let qty = self.whole_lots(good, wanted.min(affordable).min(stock));
            if qty == 0 {
                if shopper.is_some() && wanted > 0 {
                    // Лучшее не по карману, но следующее может подойти.
                    continue;
                }
                break;
            }
            // Округляем вверх, чтобы малая покупка не стала бесплатной.
            let cost = ((price * to_units(qty)).ceil() as Money).min(left);
            self.receive(self.purse(buyer, good), seller, good, qty, cost)?;
            self.discard_old_phone(good, buyer)?;
            self.discard_old_things(good, buyer, qty)?;
            self.goods.hand_over(good, seller, buyer, qty)?;
            let mut taken = qty;
            if travels {
                was_far = true;
                self.bots.road_owed[buyer] += road;
            } else if road > 0.0 {
                let on_road = ((qty as f64 * road).ceil() as Qty).min(self.goods.shop(good, seller));
                self.goods.lose(good, seller, on_road)?;
                taken += on_road;
            }
            self.note_sale(good, seller, taken, cost, fair);
            let fifth = self.month.fifth_of(buyer);
            let (from, to) = (self.bots.village[seller], self.market_of(good, buyer) as u8);
            self.purchases.push(Purchase { good, buyer, seller, qty, cost, quality, fifth, from, to, road });
            let sales = &mut self.sales_today[good as usize];
            sales.qty += i128::from(qty);
            sales.revenue += i128::from(cost);
            wanted -= qty;
            left -= cost;
            appetite = None;
        }
        Ok(budget - left)
    }

    /// Стоит ли ехать к этому продавцу: за едой – только когда дома её не хватит и на день, за остальным – если
    /// уже первая вещь оправдает и цену, и дорогу.
    fn is_worth_the_road(
        &self,
        good: Good,
        buyer: usize,
        offer: &Offer,
        appetite: Option<&Appetite>,
    ) -> bool {
        if good == Good::Food {
            return self.lacks_food(buyer);
        }
        let price = offer.full_price(good, 1.0);
        match appetite {
            Some(appetite) => self.worth_taking_with(good, appetite, offer.quality, price) > 0,
            None if good == Good::Tools => self.is_tool_worth_to_team(buyer, price),
            None => true,
        }
    }

    /// Не хватает еды и на день: тогда за ней стоит ехать.
    fn lacks_food(&self, bot: usize) -> bool {
        to_units(self.goods.own(Good::Food, bot)) < self.config.consumption.food_per_day
    }

    /// Что меняет продажа для продавца. У нанятого `taken` – всё его время, вместе с дорогой.
    pub(crate) fn note_sale(&mut self, good: Good, seller: usize, taken: Qty, cost: Money, fair: &Fair) {
        fair.note_sold_out(good, !self.has_goods(good, seller));
        self.bots.income_today[seller] += cost as f64;
        self.charge_cargo(good, seller, taken);
        self.note_cargo_sale(good, seller, cost as f64);
        self.bots.sold_today[good as usize][seller] = true;
        if self.is_trade_of(good, seller) {
            self.bots.price_search[seller].record_sale(taken, cost);
            self.bots.taken_today[seller] += taken;
        }
    }
}

/// Раскладывает продавцов от дешёвых к дорогим, при равной цене – в прежнем порядке. Предложений мало, и место
/// каждого быстрее посчитать, чем искать перестановками: процессору не приходится угадывать исход сравнений.
fn sort_by_price(met: &[Offer], prices: &[f64], sorted: &mut Vec<Offer>) {
    sorted.clear();
    sorted.extend_from_slice(met);
    for (i, (&offer, &price)) in met.iter().zip(prices).enumerate() {
        let before = prices[..i].iter().map(|&other| usize::from(other <= price)).sum::<usize>();
        let after = prices[i + 1..].iter().map(|&other| usize::from(other < price)).sum::<usize>();
        sorted[before + after] = offer;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::needs::Need;

    /// Покупатель 0 и продавцы с единицей еды каждый. Личных запасов ни у кого нет.
    fn food_market(prices: &[f64]) -> World {
        let mut config = default_config();
        config.population = prices.len() as u32 + 1;
        config.initial_money.deviation = 0;
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.day = 1;
        for (seller, &price) in (1..).zip(prices) {
            world.goods.produce(Good::Food, seller, UNIT).unwrap();
            world.bots.price[Good::Food as usize][seller] = price;
        }
        world
    }

    fn visit(world: &mut World, buyer: usize) {
        let mut fair = world.open_fair();
        let mut rng = world.rng(buyer, Purpose::Offers);
        world.go_shopping(buyer, &mut fair, &mut rng).unwrap();
    }

    #[test]
    fn buyer_takes_cheapest_offers_first() {
        let mut world = food_market(&[300.0, 100.0, 200.0]);
        // Нужно три единицы, но бюджет ограничен долей денег.
        world.bots.satisfaction[Need::Food as usize][0] = 1.0;
        world.config.market.daily_share = 150.0 / world.money(0) as f64;
        visit(&mut world, 0);
        assert_eq!(world.goods.shop(Good::Food, 2), 0, "самое дешёвое раскуплено");
        assert_eq!(world.goods.shop(Good::Food, 3), 750, "на остаток куплена четверть по 200");
        assert_eq!(world.goods.shop(Good::Food, 1), UNIT, "дорогое не тронуто");
    }

    /// Начатая вещь не продаётся и не считается предложением, а еду можно взять любой долей.
    #[test]
    fn clothes_are_sold_only_in_whole_units() {
        let mut world = food_market(&[250.0, 250.0]);
        world.config.market.daily_share = 1.0;
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.goods.produce(Good::Clothes, 1, 2 * UNIT + 700).unwrap();
        world.goods.produce(Good::Clothes, 2, 900).unwrap();
        world.goods.produce(Good::Food, 1, 700).unwrap();
        visit(&mut world, 0);
        assert_eq!(world.goods.own(Good::Clothes, 0), 2 * UNIT);
        assert_eq!(world.goods.shop(Good::Clothes, 1), 700);
        assert_eq!(world.goods.shop(Good::Clothes, 2), 900);
        assert_eq!(world.goods.own(Good::Food, 0), 700);
    }

    #[test]
    fn scarce_food_is_shared_regardless_of_bot_index() {
        let mut world = food_market(&[500.0; 40]);
        let seller = 40;
        let start = world.money(0);
        for day in 1..=400 {
            world.day = day;
            world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
            // Каждый хочет три единицы, а на всех есть только шесть.
            world.goods.produce(Good::Food, seller, 6 * UNIT).unwrap();
            world.trade().unwrap();
        }
        let spent =
            |bots: std::ops::Range<usize>| -> Money { bots.map(|bot| start - world.money(bot)).sum() };
        let (first, second) = (spent(0..20) as f64, spent(20..40) as f64);
        assert!(first > 0.0 && (first / second - 1.0).abs() < 0.2, "{first} и {second}");
    }

    /// Сколько раз из `days` дней покупатель 0 встретит каждого продавца одежды, если за день обходит одного.
    fn meetings(world: &mut World, days: u32) -> Vec<u32> {
        world.config.market.offers = 1;
        let mut met = vec![0; world.bots.len()];
        for day in 1..=days {
            world.day = day;
            let mut fair = world.open_fair();
            let mut rng = world.rng(0, Purpose::Offers);
            world.find_offers(Good::Clothes, 0, &mut fair, &mut rng);
            fair.offers_mut(Good::Clothes).iter().for_each(|offer| met[offer.seller] += 1);
        }
        met
    }

    /// Владельца с двумя работниками встречают втрое чаще, чем такого же мастера без работников. Проверяем оба
    /// способа выбирать продавцов: когда их много и когда мало.
    #[test]
    fn firm_is_met_as_often_as_it_has_people() {
        use crate::hiring::tests::{OWNER, open, workshop};
        const DAYS: u32 = 20_000;
        for distance in [false, true] {
            let mut world = workshop(10);
            // Покупатель – бот 0, поэтому фирма у другого.
            let owner = OWNER + 1;
            world.config.switches.distance = distance;
            world.bots.village.fill(0);
            world.bots.home_village.fill(0);
            open(&mut world, 1.0, 1_000_000);
            world.bots.firm.swap(OWNER, owner);
            for seller in 1..=2 {
                world.goods.produce(Good::Clothes, seller, UNIT).unwrap();
            }
            for worker in [5, 6] {
                world.hire(worker, owner).unwrap();
            }
            let share = |world: &mut World| {
                let met = meetings(world, DAYS);
                assert_eq!(met[1] + met[2], DAYS);
                f64::from(met[1]) / f64::from(DAYS)
            };
            assert!((share(&mut world) - 0.75).abs() < 0.015, "три прилавка против одного");
            assert_eq!(world.bots.reach[owner], 20.0, "накопленная известность прежняя");
            world.dismiss(5).unwrap();
            assert!((share(&mut world) - 2.0 / 3.0).abs() < 0.015, "остались двое");
            world.config.switches.firm_reach = false;
            assert!((share(&mut world) - 0.5).abs() < 0.015, "правило выключено");
        }
    }

    /// Пятерых продавцов покупатель обходит всех, из шести кого-то пропускает.
    #[test]
    fn meetings_without_choice_are_counted() {
        for distance in [false, true] {
            for (sellers, unavoidable) in [(5, 5), (6, 0)] {
                let mut world = food_market(&vec![100.0; sellers]);
                world.config.switches.distance = distance;
                world.bots.village.fill(0);
                world.bots.home_village.fill(0);
                let mut fair = world.open_fair();
                let mut rng = world.rng(0, Purpose::Offers);
                world.find_offers(Good::Food, 0, &mut fair, &mut rng);
                let expected = Meetings { all: 5, unavoidable, ..Meetings::default() };
                assert_eq!(fair.meetings[Good::Food as usize], expected, "продавцов {sellers}");
            }
        }
    }

    #[test]
    fn hungry_bot_spends_larger_share_on_food() {
        let spent = |satisfaction: f64| {
            let mut world = food_market(&[60_000.0, 60_000.0]);
            world.bots.satisfaction[Need::Food as usize][0] = satisfaction;
            let before = world.money(0);
            visit(&mut world, 0);
            (before - world.money(0)) as f64 / before as f64
        };
        let market = default_config().market;
        assert!((spent(1.0) - market.daily_share).abs() < 0.01);
        assert!((spent(0.0) - market.hungry_share).abs() < 0.01);
        assert!(spent(0.5) > spent(1.0) && spent(0.5) < spent(0.0));
    }
}
