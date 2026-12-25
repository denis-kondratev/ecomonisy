//! Рынок: покупатель видит несколько случайных продавцов и берёт самое дешёвое (раздел 6 описания).

use crate::goods::{Qty, UNIT, to_qty, to_units, total_units};
use crate::math::pow;
use crate::needs::NEEDS;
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
struct Fair {
    sellers: [Vec<usize>; Good::COUNT],
    /// Предложения для текущего покупателя, от дешёвых к дорогим.
    offers: [Vec<usize>; Good::COUNT],
}

impl World {
    pub(crate) fn trade(&mut self) -> Result<(), SimError> {
        self.sales_today = Default::default();
        self.bots.sold_today.iter_mut().for_each(|sold| sold.fill(false));
        let bots = self.bots.len();
        let mut fair = Fair {
            sellers: Good::ALL.map(|good| (0..bots).filter(|&bot| self.goods.shop(good, bot) > 0).collect()),
            offers: Default::default(),
        };
        for buyer in self.buyer_order() {
            let mut rng = self.rng(buyer, Purpose::Offers);
            self.buy_for_needs(buyer, &mut fair, &mut rng)?;
            self.invest_in_tools(buyer, &mut fair, &mut rng)?;
        }
        for good in Good::ALL {
            if let Some(price) = self.sales_today[good as usize].average_price() {
                self.market_price[good as usize] = price;
            }
        }
        Ok(())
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

    /// Еда и одежда: первым идёт товар с большей пользой на единицу цены.
    fn buy_for_needs(&mut self, buyer: usize, fair: &mut Fair, rng: &mut Rng) -> Result<(), SimError> {
        let money = self.money(buyer) as f64;
        let mut plan = NEEDS.map(|good| {
            if self.wanted(good, buyer) == 0 {
                return (good, 0.0);
            }
            self.find_offers(good, buyer, fair, rng);
            let best = fair.offers[good as usize].first();
            (good, best.map_or(0.0, |&seller| self.priority(good, buyer) / self.price(good, seller)))
        });
        plan.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (good, value) in plan {
            if value > 0.0 {
                let budget = (money * self.spending_share(good, buyer)) as Money;
                self.buy(good, buyer, self.wanted(good, buyer), budget, &fair.offers[good as usize])?;
            }
        }
        Ok(())
    }

    /// Инструменты – вложение: бот докупает их, пока они окупаются за заданный срок.
    fn invest_in_tools(&mut self, buyer: usize, fair: &mut Fair, rng: &mut Rng) -> Result<(), SimError> {
        // Кто сегодня не работал, тому инструменты не окупятся ни по какой цене.
        if self.bots.labor[buyer] == 0.0 {
            return Ok(());
        }
        self.find_offers(Good::Tools, buyer, fair, rng);
        let offers = &fair.offers[Good::Tools as usize];
        let Some(&cheapest) = offers.first() else { return Ok(()) };
        let wanted = self.profitable_tools(buyer, self.price(Good::Tools, cheapest));
        let budget = self.money(buyer) as f64 * self.config.market.tools_share;
        self.buy(Good::Tools, buyer, wanted, budget as Money, offers)
    }

    /// Сколько ещё инструментов окупится при такой цене и сегодняшней загрузке.
    ///
    /// Инструмент окупается, если `прирост дневной выручки * payback >= цена`. Прирост выручки –
    /// производная выпуска по капиталу, отсюда предельный размер капитала.
    pub(crate) fn profitable_tools(&self, bot: usize, tool_price: f64) -> Qty {
        let production = &self.config.production;
        let owned = self.goods.own(Good::Tools, bot);
        let profession = self.bots.profession[bot];
        let exponent = production.capital_exponent;
        let revenue_at_unit_capital = self.full_output(bot)
            / pow(production.bare_hands + to_units(owned), exponent)
            * pow(self.bots.labor[bot], production.labor_exponent)
            * self.health(bot)
            * self.price(profession, bot);
        let payback = self.config.market.tool_payback_days;
        let capital = pow(exponent * revenue_at_unit_capital * payback / tool_price, 1.0 / (1.0 - exponent));
        (to_qty(capital - production.bare_hands) - owned).max(0)
    }

    /// Насколько сильно бот хочет товар: польза единицы, раздел 4 описания.
    fn priority(&self, good: Good, bot: usize) -> f64 {
        let needs = &self.config.needs;
        let need = needs.get(good);
        // Товар нужен на завтра, поэтому считаем, что сегодняшний спад уже случился.
        let after_decay =
            |good: Good| (self.bots.satisfaction[good as usize][bot] - needs.get(good).decay).clamp(0.0, 1.0);
        let priority = need.preference * (1.0 - after_decay(good));
        let consumption = &self.config.consumption;
        match good {
            Good::Food => priority * need.effect / consumption.food_per_day,
            _ => {
                let food_closed = (after_decay(Good::Food) / needs.threshold).min(1.0);
                let gate = 1.0 - needs.order * (1.0 - food_closed);
                let daily_norm = consumption.wardrobe * consumption.clothes_wear;
                priority * gate * self.satiety(bot) * need.effect / daily_norm
            }
        }
    }

    /// Наибольшая доля денег, которую бот потратит на товар за день.
    pub(crate) fn spending_share(&self, good: Good, bot: usize) -> f64 {
        let market = &self.config.market;
        match good {
            Good::Food => {
                let hunger = 1.0 - self.bots.satisfaction[Good::Food as usize][bot];
                market.food_share + (market.hungry_food_share - market.food_share) * hunger
            }
            Good::Clothes => market.clothes_share,
            Good::Tools => market.tools_share,
        }
    }

    pub(crate) fn price(&self, good: Good, seller: usize) -> f64 {
        self.bots.price[good as usize][seller]
    }

    /// Случайные продавцы, от дешёвых к дорогим. При равной цене порядок остаётся случайным.
    fn find_offers(&self, good: Good, buyer: usize, fair: &mut Fair, rng: &mut Rng) {
        let sellers = &mut fair.sellers[good as usize];
        let offers = &mut fair.offers[good as usize];
        let limit = self.config.market.offers as usize;
        offers.clear();
        // Повторы, распроданные и сам покупатель расходуют попытки, поэтому берём их с запасом.
        for _ in 0..limit * 4 {
            if sellers.is_empty() || offers.len() == limit {
                break;
            }
            let pick = rng.below(sellers.len());
            let seller = sellers[pick];
            if self.goods.shop(good, seller) == 0 {
                sellers.swap_remove(pick);
            } else if seller != buyer && !offers.contains(&seller) {
                offers.push(seller);
            }
        }
        offers.sort_by(|&a, &b| self.price(good, a).total_cmp(&self.price(good, b)));
    }

    /// Покупает у самых дешёвых, пока хватает бюджета и товара.
    fn buy(
        &mut self,
        good: Good,
        buyer: usize,
        mut wanted: Qty,
        mut budget: Money,
        offers: &[usize],
    ) -> Result<(), SimError> {
        for &seller in offers {
            let price = self.price(good, seller);
            let affordable = (budget as f64 * UNIT as f64 / price) as Qty;
            let qty = wanted.min(affordable).min(self.goods.shop(good, seller));
            if qty == 0 {
                break;
            }
            // Округляем вверх, чтобы малая покупка не стала бесплатной.
            let cost = ((price * to_units(qty)).ceil() as Money).min(budget);
            self.ledger.transfer(self.bots.accounts[buyer], self.bots.accounts[seller], cost)?;
            self.goods.hand_over(good, seller, buyer, qty)?;
            let sales = &mut self.sales_today[good as usize];
            sales.qty += i128::from(qty);
            sales.revenue += i128::from(cost);
            self.bots.income_today[seller] += cost as f64;
            self.bots.sold_today[good as usize][seller] = true;
            wanted -= qty;
            budget -= cost;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;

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
        let mut fair = Fair {
            sellers: Good::ALL
                .map(|good| (0..world.bots.len()).filter(|&bot| world.goods.shop(good, bot) > 0).collect()),
            offers: Default::default(),
        };
        let mut rng = world.rng(buyer, Purpose::Offers);
        world.buy_for_needs(buyer, &mut fair, &mut rng).unwrap();
    }

    #[test]
    fn buyer_takes_cheapest_offers_first() {
        let mut world = food_market(&[300.0, 100.0, 200.0]);
        // Нужно три единицы, но бюджет ограничен долей денег.
        world.bots.satisfaction[Good::Food as usize][0] = 1.0;
        let budget = world.money(0) as f64 * world.config.market.food_share;
        world.config.market.food_share *= 150.0 / budget;
        visit(&mut world, 0);
        assert_eq!(world.goods.shop(Good::Food, 2), 0, "самое дешёвое раскуплено");
        assert_eq!(world.goods.shop(Good::Food, 3), 750, "на остаток куплена четверть по 200");
        assert_eq!(world.goods.shop(Good::Food, 1), UNIT, "дорогое не тронуто");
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
            world.bots.satisfaction[Good::Food as usize][0] = satisfaction;
            let before = world.money(0);
            visit(&mut world, 0);
            (before - world.money(0)) as f64 / before as f64
        };
        let market = default_config().market;
        assert!((spent(1.0) - market.food_share).abs() < 0.01);
        assert!((spent(0.0) - market.hungry_food_share).abs() < 0.01);
        assert!(spent(0.5) > spent(1.0) && spent(0.5) < spent(0.0));
    }

    #[test]
    fn hunger_puts_food_before_clothes() {
        let mut world = food_market(&[500.0]);
        let (food, clothes) = (Good::Food as usize, Good::Clothes as usize);
        world.bots.satisfaction[clothes][0] = 0.0;
        world.bots.satisfaction[food][0] = 1.0;
        let calm = world.priority(Good::Clothes, 0);
        world.bots.satisfaction[food][0] = 0.3;
        assert!(world.priority(Good::Clothes, 0) < calm / 2.0);
        world.bots.satisfaction[food][0] = 0.0;
        assert_eq!(world.priority(Good::Clothes, 0), 0.0);
        assert!(world.priority(Good::Food, 0) > 0.0);
    }

    #[test]
    fn tools_are_bought_only_if_they_pay_back() {
        let mut world = food_market(&[500.0]);
        world.bots.labor[0] = 1.0;
        let price = world.config.goods.tools.initial_price;
        let bought = world.profitable_tools(0, price);
        assert!(bought > 0);
        assert!(world.profitable_tools(0, price * 2.0) < bought);
        assert_eq!(world.profitable_tools(0, price * 1000.0), 0);

        // Последняя купленная доля окупается ровно за заданный срок.
        world.goods = Goods::new(world.bots.len(), [0, 0, bought]);
        assert!(world.profitable_tools(0, price) <= 1);
        let profession = world.bots.profession[0];
        let before = world.full_output(0);
        world.goods = Goods::new(world.bots.len(), [0, 0, bought + 10]);
        let extra = (world.full_output(0) - before) * world.health(0) * world.price(profession, 0);
        let payback = price * 0.01 / extra;
        assert!((payback / world.config.market.tool_payback_days - 1.0).abs() < 0.02, "{payback}");
    }

    #[test]
    fn idle_bot_does_not_invest() {
        let mut world = food_market(&[500.0]);
        world.bots.labor[0] = 0.0;
        assert_eq!(world.profitable_tools(0, 1.0), 0);
    }
}
