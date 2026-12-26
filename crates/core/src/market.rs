//! Рынок: покупатель видит несколько случайных продавцов и берёт самое дешёвое (раздел 6 описания).

use std::cell::Cell;

use crate::choice::Shopper;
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

/// Торговый день: кто продаёт и что видит текущий покупатель.
pub(crate) struct Fair {
    sellers: [Vec<usize>; Good::COUNT],
    /// Те же продавцы с охватом. Пусто, если правило об охвате выключено.
    crowds: [Crowd; Good::COUNT],
    /// Предложения для текущего покупателя, от дешёвых к дорогим.
    offers: [Vec<usize>; Good::COUNT],
    /// Цены предложений в том порядке, в котором они встретились.
    prices: Vec<f64>,
    met: Vec<usize>,
    /// Номер последнего поиска, в котором встретился продавец: так повторы видны сразу.
    seen: Vec<u32>,
    searches: u32,
    /// Лучшее на рынке утром: цены по возрастанию и качество, которого дешевле не найти.
    best: [Vec<(f64, f64)>; Good::COUNT],
    /// Сколько продавцов уже всё распродали, но ещё не вычеркнуты из очереди.
    sold_out: [Cell<u32>; Good::COUNT],
    /// Артисты, которые собирают концерты, и сколько дней до следующего. 0 – сегодня.
    pub concerts: Vec<(usize, u32)>,
}

impl Fair {
    pub fn offers_mut(&mut self, good: Good) -> &mut Vec<usize> {
        &mut self.offers[good as usize]
    }

    pub fn cheapest(&self, good: Good) -> f64 {
        self.best[good as usize].first().map_or(f64::INFINITY, |&(price, _)| price)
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
}

impl World {
    pub(crate) fn trade(&mut self) -> Result<(), SimError> {
        self.sales_today = Default::default();
        self.purchases.clear();
        self.bots.sold_today.iter_mut().for_each(|sold| sold.fill(false));
        let mut fair = self.open_fair();
        for buyer in self.buyer_order() {
            let mut rng = self.rng(buyer, Purpose::Offers);
            self.go_shopping(buyer, &mut fair, &mut rng)?;
        }
        for good in Good::ALL {
            if let Some(price) = self.sales_today[good as usize].average_price() {
                self.market_price[good as usize] = price;
                self.market_quality[good as usize] = self.sold_quality(good);
            }
        }
        Ok(())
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
        let sellers = |good| (0..self.bots.len()).filter(|&bot| self.has_goods(good, bot)).collect();
        let sellers: [Vec<usize>; Good::COUNT] = Good::ALL.map(sellers);
        let crowds = Good::ALL.map(|good| self.crowd(&sellers[good as usize]));
        let concerts = if self.config.switches.concerts {
            let artists = self.workers_of(Good::Shows).into_iter();
            let rare = artists.filter(|&artist| self.bots.show_every[artist] > 1);
            rare.map(|artist| (artist, self.days_to_show(artist))).collect()
        } else {
            Vec::new()
        };
        let best = Good::ALL.map(|good| self.best_offers(good, &sellers[good as usize]));
        Fair {
            sellers,
            crowds,
            offers: Default::default(),
            prices: Vec::new(),
            met: Vec::new(),
            seen: vec![0; self.bots.len()],
            searches: 0,
            best,
            sold_out: Default::default(),
            concerts,
        }
    }

    fn best_offers(&self, good: Good, sellers: &[usize]) -> Vec<(f64, f64)> {
        // Где заранее не смотрят, хорошо ли искать, хватает самой низкой цены.
        if matches!(good, Good::Food | Good::Clothes | Good::Shows) {
            return Vec::new();
        }
        let offers = sellers.iter().map(|&bot| (self.price(good, bot), self.goods.shop_quality(good, bot)));
        let mut offers: Vec<(f64, f64)> = offers.collect();
        offers.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
        let mut best = 0.0;
        offers.retain(|&(_, quality)| {
            let is_best = quality > best;
            best = quality.max(best);
            is_best
        });
        offers
    }

    /// Есть ли сегодня на всём рынке хоть одна вещь, которую боту стоит купить. Если нет, искать незачем.
    pub(crate) fn may_find(&self, good: Good, shopper: &Shopper, fair: &Fair) -> bool {
        fair.best[good as usize].iter().take_while(|&&(price, _)| price <= shopper.limit).any(
            |&(price, quality)| {
                self.is_better(good, shopper, quality) && self.worth(good, shopper, quality) > price
            },
        )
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

    /// Есть ли у бота что продать. Начатая вещь не продаётся.
    pub(crate) fn has_goods(&self, good: Good, bot: usize) -> bool {
        self.goods.shop(good, bot) >= self.lot(good)
    }

    /// Случайные продавцы, от дешёвых к дорогим. При равной цене порядок остаётся случайным.
    /// Продавцов с большим охватом покупатель встречает чаще.
    /// Возвращает лучшую цену, а без предложений или при своём товаре – рыночную.
    pub(crate) fn find_offers(&self, good: Good, buyer: usize, fair: &mut Fair, rng: &mut Rng) -> f64 {
        let sellers = &mut fair.sellers[good as usize];
        let crowd = &mut fair.crowds[good as usize];
        let by_reach = self.config.switches.reach;
        let limit = self.config.market.offers as usize;
        let (prices, met, seen) = (&mut fair.prices, &mut fair.met, &mut fair.seen);
        let (lot, stock, asked) = (self.lot(good), self.goods.shops(good), &self.bots.price[good as usize]);
        met.clear();
        prices.clear();
        fair.searches += 1;
        let search = fair.searches;
        // Самого покупателя считаем уже встреченным.
        seen[buyer] = search;
        // У еды и одежды случайность общая: число бросков за едой меняет, каких портных увидит бот.
        let may_stop_early = !matches!(good, Good::Food | Good::Clothes);
        let own = usize::from(stock[buyer] >= lot);
        let sold_out = &fair.sold_out[good as usize];
        let mut present = if by_reach { crowd.present() } else { sellers.len() };
        let mut total = crowd.total();
        // Повторы, распроданные и сам покупатель расходуют попытки, поэтому берём их с запасом.
        for _ in 0..limit * 4 {
            let nobody = if by_reach { total == 0 } else { sellers.is_empty() };
            if nobody || met.len() == limit {
                break;
            }
            if may_stop_early && met.len() + own == present {
                // Больше встретить некого.
                break;
            }
            let pick = if by_reach { crowd.pick(rng.below_u64(total)) } else { rng.below(sellers.len()) };
            let seller = sellers[pick];
            if stock[seller] < lot {
                sold_out.set(sold_out.get() - 1);
                if by_reach {
                    crowd.remove(pick);
                    (present, total) = (crowd.present(), crowd.total());
                } else {
                    sellers.swap_remove(pick);
                    present = sellers.len();
                }
            } else if seen[seller] != search {
                seen[seller] = search;
                prices.push(asked[seller]);
                met.push(seller);
            }
        }
        let offers = &mut fair.offers[good as usize];
        sort_by_price(met, prices, offers);
        match offers.first() {
            Some(&cheapest) if own == 0 => asked[cheapest],
            _ => self.market_price[good as usize],
        }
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
        for &seller in &fair.offers[good as usize] {
            let price = self.price(good, seller);
            let affordable = (left as f64 * UNIT as f64 / price) as Qty;
            let quality = self.goods.shop_quality(good, seller);
            if let Some(shopper) = shopper {
                wanted = wanted.min(self.worth_taking(good, shopper, quality, price));
            }
            let qty = self.whole_lots(good, wanted.min(affordable).min(self.goods.shop(good, seller)));
            if qty == 0 {
                if shopper.is_some() && wanted > 0 {
                    // Лучшее не по карману, но следующее может подойти.
                    continue;
                }
                break;
            }
            // Округляем вверх, чтобы малая покупка не стала бесплатной.
            let cost = ((price * to_units(qty)).ceil() as Money).min(left);
            self.ledger.transfer(self.bots.accounts[buyer], self.bots.accounts[seller], cost)?;
            self.discard_old_phone(good, buyer)?;
            self.discard_old_things(good, buyer, qty)?;
            self.goods.hand_over(good, seller, buyer, qty)?;
            fair.note_sold_out(good, !self.has_goods(good, seller));
            let fifth = self.month.fifth_of(buyer);
            self.purchases.push(Purchase { good, buyer, seller, qty, cost, quality, fifth });
            let sales = &mut self.sales_today[good as usize];
            sales.qty += i128::from(qty);
            sales.revenue += i128::from(cost);
            self.bots.income_today[seller] += cost as f64;
            self.bots.sold_today[good as usize][seller] = true;
            if good == self.bots.profession[seller] {
                self.bots.price_search[seller].record_sale(qty, cost);
                self.bots.taken_today[seller] += qty;
            }
            wanted -= qty;
            left -= cost;
        }
        Ok(budget - left)
    }
}

/// Раскладывает продавцов от дешёвых к дорогим, при равной цене – в прежнем порядке. Предложений мало, и место
/// каждого быстрее посчитать, чем искать перестановками: процессору не приходится угадывать исход сравнений.
fn sort_by_price(met: &[usize], prices: &[f64], sorted: &mut Vec<usize>) {
    sorted.clear();
    sorted.resize(met.len(), 0);
    for (i, (&seller, &price)) in met.iter().zip(prices).enumerate() {
        let before = prices[..i].iter().map(|&other| usize::from(other <= price)).sum::<usize>();
        let after = prices[i + 1..].iter().map(|&other| usize::from(other < price)).sum::<usize>();
        sorted[before + after] = seller;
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
