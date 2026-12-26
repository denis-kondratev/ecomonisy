//! Сёла: у каждого свой рынок и своя земля, а дорога между ними стоит времени (раздел 6 описания).

use serde::{Deserialize, Serialize};

use crate::goods::to_units;
use crate::pricing::Earnings;
use crate::rng::{Purpose, Rng};
use crate::social::map_village;
use crate::{Good, World, WorldConfig};

/// Что известно о товаре на рынке одного села.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Stall {
    /// Средняя цена единицы и среднее качество в последний день, когда товар покупали.
    pub price: f64,
    pub quality: f64,
    /// День последней продажи, 0 – не продавали.
    pub sold_on: u32,
    /// Сколько единиц товара для себя покупают за день жители села, здесь или в другом месте. Среднее.
    pub demand: f64,
}

/// Карта и рынки сёл.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Villages {
    pub count: usize,
    /// Расстояние между серединами сёл в клетках: `distance[откуда * count + куда]`.
    distance: Vec<f64>,
    /// Какую часть дня занимает эта дорога.
    road: Vec<f64>,
    /// Во сколько раз местный выпуск больше обычного: `land[село][товар]`.
    pub land: Vec<[f64; Good::COUNT]>,
    pub stalls: Vec<[Stall; Good::COUNT]>,
}

impl Villages {
    pub fn new(config: &WorldConfig) -> Self {
        let per_side = config.villages.per_side as usize;
        let count = per_side * per_side;
        let cells = crate::social::map_side(config.population as usize) as f64 / per_side as f64;
        let distance = |pair: usize| {
            let (a, b) = (pair / count, pair % count);
            let (dx, dy) = ((a % per_side).abs_diff(b % per_side), (a / per_side).abs_diff(b / per_side));
            cells * ((dx * dx + dy * dy) as f64).sqrt()
        };
        let distance: Vec<f64> = (0..count * count).map(distance).collect();
        let land = (0..count).map(|village| {
            let mut rng = Rng::new(u64::from(config.seed), 0, village as u32, Purpose::Land);
            Good::ALL.map(|good| {
                let draw = rng.uniform();
                if config.switches.land && good.is_carried() {
                    config.land.min + draw * (config.land.max - config.land.min)
                } else {
                    1.0
                }
            })
        });
        Self {
            count,
            road: distance.iter().map(|cells| config.villages.road_days * cells).collect(),
            distance,
            land: land.collect(),
            stalls: vec![[Stall::default(); Good::COUNT]; count],
        }
    }

    pub fn distance(&self, from: usize, to: usize) -> f64 {
        self.distance[from * self.count + to]
    }
}

/// Село каждого бота по его месту на карте.
pub(crate) fn homes(config: &WorldConfig) -> Vec<u8> {
    let (population, per_side) = (config.population as usize, config.villages.per_side as usize);
    (0..population).map(|bot| map_village(bot, population, per_side) as u8).collect()
}

/// Карта.
impl World {
    /// Село, где стоит дом бота.
    pub fn home_village(&self, bot: usize) -> usize {
        usize::from(self.bots.home_village[bot])
    }

    /// Село, где бот сейчас. Уезжают только торговцы.
    pub fn village(&self, bot: usize) -> usize {
        usize::from(self.bots.village[bot])
    }

    pub fn village_count(&self) -> usize {
        self.villages.count
    }

    /// Расстояние между серединами сёл, в клетках карты.
    pub fn village_distance(&self, from: usize, to: usize) -> f64 {
        self.villages.distance(from, to)
    }

    /// Во сколько раз выпуск в селе больше обычного.
    pub fn land(&self, good: Good, village: usize) -> f64 {
        self.villages.land[village][good as usize]
    }

    /// То же для бота. О земле своего села он знает.
    pub(crate) fn land_factor(&self, good: Good, bot: usize) -> f64 {
        if self.config.switches.land { self.land(good, self.home_village(bot)) } else { 1.0 }
    }

    /// Какую часть дня занимает дорога между сёлами.
    pub(crate) fn road_between(&self, from: usize, to: usize) -> f64 {
        self.villages.road[from * self.villages.count + to]
    }

    /// Сколько дня уйдёт на дорогу, если покупать у этого продавца. За товаром едет покупатель, а мастер, которого
    /// нанимают, – к покупателю: строитель к его дому, врач и учитель туда, где он сейчас.
    pub(crate) fn road(&self, good: Good, buyer: usize, seller: usize) -> f64 {
        if !self.config.switches.distance {
            return 0.0;
        }
        self.road_between(self.village(seller), self.market_of(good, buyer))
    }

    /// Село, где боту нужен товар: дом строят на родине, остальное покупают там, где бот сейчас.
    pub(crate) fn market_of(&self, good: Good, buyer: usize) -> usize {
        if good == Good::Housing { self.home_village(buyer) } else { self.village(buyer) }
    }

    /// Дорога до соседнего села: ближе чужого продавца не бывает.
    pub(crate) fn shortest_road(&self) -> f64 {
        if self.villages.count > 1 { self.road_between(0, 1) } else { 0.0 }
    }

    /// Во сколько бот ценит время в дороге: в свой обычный доход. Кого нанимают, тот берёт за дорогу в цене.
    pub(crate) fn toll(&self, good: Good, buyer: usize, road: f64) -> f64 {
        if road == 0.0 || good.is_hired() { 0.0 } else { road * self.bots.income[buyer].max(0.0) }
    }

    /// Сколько времени нанятый тратит на час работы вместе с дорогой.
    pub(crate) fn with_road(good: Good, road: f64) -> f64 {
        if good.is_hired() { 1.0 + road } else { 1.0 }
    }

    /// Во что обойдётся единица товара у этого продавца. Дорога целиком ложится на одну покупку: из `units` единиц.
    pub(crate) fn full_price(&self, good: Good, buyer: usize, seller: usize, units: f64) -> f64 {
        let price = self.price(good, seller);
        let road = self.road(good, buyer, seller);
        if road == 0.0 {
            return price;
        }
        price * Self::with_road(good, road) + self.toll(good, buyer, road) / units
    }

    /// Утро: вчерашняя дорога отнимает часть рабочего дня. Возвращает, сколько от него осталось.
    pub(crate) fn time_after_road(&mut self, bot: usize) -> f64 {
        let owed = &mut self.bots.road_owed[bot];
        let lost = owed.min(1.0);
        *owed -= lost;
        1.0 - lost
    }
}

/// Цены и доходы по сёлам.
impl World {
    /// Что бот знает о цене и качестве товара: по своему селу, а если там его давно не продавали – по миру.
    fn known_market(&self, good: Good, village: usize) -> (f64, f64) {
        let world = (self.market_price[good as usize], self.market_quality[good as usize]);
        if !self.config.switches.distance {
            return world;
        }
        let stall = &self.villages.stalls[village][good as usize];
        if self.is_remembered(stall) { (stall.price, stall.quality) } else { world }
    }

    /// Почём в селе вещь качества 1. `None` – её там давно не продавали.
    pub fn village_price(&self, good: Good, village: usize) -> Option<f64> {
        let stall = &self.villages.stalls[village][good as usize];
        self.is_remembered(stall).then_some(stall.price / stall.quality)
    }

    fn is_remembered(&self, stall: &Stall) -> bool {
        stall.sold_on > 0 && self.day - stall.sold_on <= self.config.villages.price_memory
    }

    /// Обычное качество товара в селе.
    pub(crate) fn usual_quality(&self, good: Good, village: usize) -> f64 {
        self.known_market(good, village).1
    }

    /// Рыночная цена там, где бот сейчас.
    pub(crate) fn local_price(&self, good: Good, bot: usize) -> f64 {
        self.known_market(good, self.village(bot)).0
    }

    /// Рыночная цена в родном селе.
    pub(crate) fn home_price(&self, good: Good, bot: usize) -> f64 {
        self.known_market(good, self.home_village(bot)).0
    }

    /// Рыночная цена вещи такого качества в селе, если считать, что цена растёт вместе с трудом.
    pub(crate) fn fair_price_in(&self, good: Good, village: usize, quality: f64) -> f64 {
        let (price, usual) = self.known_market(good, village);
        price * quality / usual
    }

    /// Вечер рынка: средние цены дня по сёлам и сколько покупают жители. Покупки торговцев тоже говорят о цене,
    /// но не о том, сколько нужно самим жителям.
    pub(crate) fn update_stalls(&mut self) {
        const EMPTY: [f64; Good::COUNT] = [0.0; Good::COUNT];
        let count = self.villages.count;
        // Единицы, выручка и качество.
        let mut sold = vec![[(0.0, 0.0, 0.0); Good::COUNT]; count];
        let mut bought = vec![EMPTY; count];
        for purchase in self.purchases.iter().chain(&self.resales) {
            let units = to_units(purchase.qty);
            let day = &mut sold[usize::from(purchase.from)][purchase.good as usize];
            // Время в пути мастер продаёт по той же цене.
            day.0 += units * Self::with_road(purchase.good, purchase.road);
            day.1 += purchase.cost as f64;
            day.2 += units * purchase.quality;
        }
        for purchase in &self.purchases {
            bought[usize::from(purchase.to)][purchase.good as usize] += to_units(purchase.qty);
        }
        let days = f64::from(self.day.min(self.config.villages.price_memory));
        for (village, stalls) in self.villages.stalls.iter_mut().enumerate() {
            for (i, stall) in stalls.iter_mut().enumerate() {
                let (units, revenue, quality) = sold[village][i];
                if units > 0.0 {
                    let judged = self.config.switches.quality && Good::ALL[i].has_quality();
                    stall.price = revenue / units;
                    stall.quality = if judged { quality / units } else { 1.0 };
                    stall.sold_on = self.day;
                }
                stall.demand += (bought[village][i] - stall.demand) / days;
            }
        }
    }

    /// Средние доходы профессий в каждом селе. Без сёл – пусто.
    pub(crate) fn count_village_earnings(&self) -> Vec<[Option<Earnings>; Good::COUNT]> {
        if !self.config.switches.distance {
            return Vec::new();
        }
        let mut sums = vec![[(0u32, 0.0, 0.0); Good::COUNT]; self.villages.count];
        for bot in (0..self.bots.len()).filter(|&bot| !self.is_training(bot)) {
            let profession = self.bots.profession[bot];
            let sum = &mut sums[self.home_village(bot)][profession as usize];
            sum.0 += 1;
            sum.1 += self.bots.income[bot];
            sum.2 += self.strength(profession, bot);
        }
        let mean = |(count, income, strength): (u32, f64, f64)| {
            let bots = f64::from(count);
            (count > 0).then_some(Earnings { income: income / bots, strength: strength / bots })
        };
        sums.into_iter().map(|village| village.map(mean)).collect()
    }

    /// Чем живёт профессия, насколько это видно боту: по мастерам своего села, а если их нет – по миру.
    pub(crate) fn known_earnings(
        &self,
        bot: usize,
        profession: Good,
        world: &[Option<Earnings>; Good::COUNT],
    ) -> Option<Earnings> {
        let here = self.village_earnings.get(self.home_village(bot));
        here.and_then(|earnings| earnings[profession as usize]).or(world[profession as usize])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::village_config;
    use crate::goods::{Goods, UNIT};
    use crate::market::Fair;
    use crate::needs::Need;
    use crate::{DAYS_PER_MONTH, DAYS_PER_YEAR};

    /// Четыре села по девять ботов, полки и запасы пусты, земля везде одна.
    fn small_world() -> World {
        let mut config = village_config();
        config.switches.land = false;
        config.population = 36;
        config.villages.per_side = 2;
        config.initial_money.deviation = 0;
        (config.market.daily_share, config.market.hungry_share) = (1.0, 1.0);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.day = 1;
        world
    }

    fn resident(world: &World, village: usize) -> usize {
        (0..world.bots.len()).find(|&bot| world.home_village(bot) == village).unwrap()
    }

    fn visit(world: &mut World, buyer: usize) -> Fair {
        let mut fair = world.open_fair();
        let mut rng = world.rng(buyer, Purpose::Offers);
        world.go_shopping(buyer, &mut fair, &mut rng).unwrap();
        fair
    }

    #[test]
    fn villages_split_the_map_and_the_road_is_symmetric() {
        let world = World::new(village_config()).unwrap();
        let mut residents = vec![0; world.village_count()];
        (0..world.bots.len()).for_each(|bot| residents[world.home_village(bot)] += 1);
        assert_eq!(residents.len(), 16);
        assert!(residents.iter().all(|count| (40..=64).contains(count)), "{residents:?}");
        assert_eq!(world.village_distance(0, 1), 8.0);
        assert_eq!(world.village_distance(3, 3), 0.0);
        assert_eq!(world.village_distance(2, 13), world.village_distance(13, 2));
        assert!((world.shortest_road() - 0.16).abs() < 1e-9);
    }

    /// Земля своя у каждого села, не меняется и касается только товаров, которые возят.
    #[test]
    fn land_differs_between_villages() {
        let world = World::new(village_config()).unwrap();
        let land = &world.config.land;
        let food: Vec<f64> = (0..16).map(|village| world.land(Good::Food, village)).collect();
        assert!(food.iter().all(|&factor| (land.min..=land.max).contains(&factor)));
        let (low, high) = food.iter().fold((9.0f64, 0.0f64), |(low, high), &x| (low.min(x), high.max(x)));
        assert!(high - low > 0.2, "{food:?}");
        assert!((0..16).all(|village| world.land(Good::Lessons, village) == 1.0));
    }

    /// Дальний продавец выигрывает, только если он дешевле и вместе с дорогой.
    #[test]
    fn far_seller_wins_only_if_cheaper_with_the_road() {
        const PRICE: f64 = 1000.0;
        let seller = |cheaper_by: f64| {
            let mut world = small_world();
            let (buyer, far) = (resident(&world, 0), resident(&world, 1));
            let near = buyer + 1;
            world.bots.income[buyer] = 2000.0;
            for bot in [near, far] {
                world.goods.produce(Good::Food, bot, 50 * UNIT).unwrap();
            }
            let units = to_units(world.wanted(Good::Food, buyer));
            let toll = world.shortest_road() * 2000.0 / units;
            world.bots.price[Good::Food as usize][near] = PRICE;
            world.bots.price[Good::Food as usize][far] = PRICE - toll * cheaper_by;
            visit(&mut world, buyer);
            let first = world.purchases.iter().find(|purchase| purchase.good == Good::Food).unwrap();
            let road = if first.seller == far { world.shortest_road() } else { 0.0 };
            assert_eq!(world.bots.road_owed[buyer], road, "дорога отнимет время завтра");
            first.seller == far
        };
        assert!(!seller(0.9), "дешевле, но дорога дороже");
        assert!(seller(1.1), "дешевле и вместе с дорогой");
    }

    /// Дорога отнимает рабочее время следующего дня. Чего за день не наверстать, переходит дальше.
    #[test]
    fn the_road_takes_working_time() {
        let mut world = small_world();
        world.bots.road_owed[0] = 1.25;
        assert_eq!(world.time_after_road(0), 0.0);
        assert_eq!(world.time_after_road(0), 0.75);
        assert_eq!(world.time_after_road(0), 1.0);
    }

    /// Мастер из другого села берёт за дорогу в цене и тратит на неё своё время.
    #[test]
    fn a_hired_master_charges_for_the_road() {
        let mut world = small_world();
        let (buyer, builder) = (resident(&world, 0), resident(&world, 1));
        for need in Need::ALL {
            world.bots.satisfaction[need as usize][buyer] = 1.0;
        }
        world.goods.produce(Good::Housing, builder, UNIT).unwrap();
        world.bots.price[Good::Housing as usize][builder] = 100.0;
        let mut fair = world.open_fair();
        let mut rng = world.rng(buyer, Purpose::HousingOffers);
        let price = world.find_offers(Good::Housing, buyer, &mut fair, &mut rng);
        let road = world.shortest_road();
        assert!((price - 100.0 * (1.0 + road)).abs() < 1e-9);
        let spent = world.buy(Good::Housing, buyer, 500, 1_000_000, &fair, None).unwrap();
        assert_eq!(spent, (500.0 * (1.0 + road) / 10.0).ceil() as i64);
        assert_eq!(world.goods.own(Good::Housing, buyer), 500);
        let gone = 500 + (500.0 * road).ceil() as i64;
        assert_eq!(world.goods.shop(Good::Housing, builder), UNIT - gone);
        assert_eq!(world.bots.road_owed[buyer], 0.0, "покупатель никуда не ездил");
        world.goods.verify().unwrap();
    }

    /// Село помнит свою цену месяц, а потом ориентируется на цену по миру.
    #[test]
    fn village_price_is_remembered_for_a_month() {
        let mut world = small_world();
        world.market_price[Good::Food as usize] = 50.0;
        world.villages.stalls[0][Good::Food as usize] =
            Stall { price: 80.0, quality: 1.0, sold_on: 1, demand: 0.0 };
        let (here, there) = (resident(&world, 0), resident(&world, 1));
        assert_eq!((world.local_price(Good::Food, here), world.local_price(Good::Food, there)), (80.0, 50.0));
        world.day = 1 + DAYS_PER_MONTH;
        assert_eq!(world.local_price(Good::Food, here), 80.0);
        world.day += 1;
        assert_eq!(world.local_price(Good::Food, here), 50.0);
    }

    /// Никто не назначает сёлам, что делать: где земля лучше, туда и собираются мастера. С едой не так: каждое село
    /// кормит себя само, поэтому на хорошей земле фермеров нужно не больше, а меньше.
    #[test]
    fn masters_gather_where_the_land_is_good() {
        let mut masters = [0; 2];
        for seed in 1..3 {
            let mut world = World::new(WorldConfig { seed, ..village_config() }).unwrap();
            for (village, land) in world.villages.land.iter_mut().enumerate() {
                *land = [1.0; Good::COUNT];
                land[Good::Tools as usize] = if village % 2 == 0 { 1.3 } else { 0.7 };
            }
            for _ in 0..3 * DAYS_PER_YEAR {
                world.step().unwrap();
            }
            for bot in (0..world.bots.len()).filter(|&bot| world.bots.profession[bot] == Good::Tools) {
                masters[world.home_village(bot) % 2] += 1;
            }
        }
        assert!(masters[0] > 2 * masters[1], "на хорошей и на плохой земле: {masters:?}");
    }
}
