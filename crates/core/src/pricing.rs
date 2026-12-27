//! Доход, себестоимость и пересмотр цен (разделы 5 и 6 описания).

use crate::choice::Shopper;
use crate::config::PriceRule;
use crate::goods::to_units;
use crate::{Good, SimError, World};

/// Чем живёт средний работник профессии.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Earnings {
    pub income: f64,
    /// Талант, опыт, машины и зал: во сколько раз работник сильнее новичка с талантом 1.
    pub strength: f64,
}

impl World {
    /// Учитывает сегодняшний доход в среднем за последние `income_days` дней работы.
    pub(crate) fn update_incomes(&mut self) {
        for bot in 0..self.bots.len() {
            if self.is_training(bot) || self.is_jobless(bot) {
                continue;
            }
            let income_days = self.income_days(bot);
            let capacity = if self.works_for_self(bot) { self.expected_sales(bot) } else { 0.0 };
            let bots = &mut self.bots;
            bots.work_days[bot] += 1;
            // Пока бот работает недавно, это обычное среднее за все дни работы.
            let days = bots.work_days[bot].min(income_days);
            bots.income[bot] += (bots.income_today[bot] - bots.income[bot]) / f64::from(days);
            let sold = to_units(bots.taken_today[bot]);
            bots.sales[bot] += (sold - bots.sales[bot]) / f64::from(days);
            let steady_days = bots.work_days[bot].min(self.config.firms.steady_days);
            bots.steady_sales[bot] += (sold - bots.steady_sales[bot]) / f64::from(steady_days);
            bots.capacity[bot] += (capacity - bots.capacity[bot]) / f64::from(days);
        }
    }

    /// Средний доход и сила мастеров в каждой профессии. `None` – никто не работает. Работники фирмы – часть силы
    /// её владельца, как машины: иначе новичок ждал бы дохода целой фирмы.
    pub(crate) fn earnings(&self) -> [Option<Earnings>; Good::COUNT] {
        Good::ALL.map(|profession| {
            let (mut count, mut income, mut strength) = (0u32, 0.0, 0.0);
            for bot in 0..self.bots.len() {
                if self.bots.profession[bot] == profession
                    && !self.is_training(bot)
                    && self.works_for_self(bot)
                {
                    count += 1;
                    income += self.bots.income[bot];
                    strength += self.business_strength(bot);
                }
            }
            let count_f = f64::from(count);
            (count > 0).then_some(Earnings { income: income / count_f, strength: strength / count_f })
        })
    }

    /// Доход, на который бот может рассчитывать в профессии. Он придёт туда со своим талантом и опытом,
    /// но без машин и без известности, поэтому дохода мастеров не ждёт.
    pub(crate) fn expected_income(&self, bot: usize, profession: Good, earnings: Earnings) -> f64 {
        let strength = if self.works_for_self(bot) || !profession.uses_tools() {
            self.strength(profession, bot)
        } else {
            // Места фирмы и её земли у него больше не будет.
            let land =
                if self.config.switches.land { self.land(profession, self.home_village(bot)) } else { 1.0 };
            self.craft(profession, bot) * land
        };
        earnings.income * strength / earnings.strength
    }

    pub(crate) fn update_prices(
        &mut self,
        earnings: &[Option<Earnings>; Good::COUNT],
    ) -> Result<(), SimError> {
        for good in Good::ALL {
            let lot = self.lot(good);
            let sold = &self.bots.sold_today[good as usize];
            let shelves = self.goods.shops(good).iter().zip(sold);
            for (days, (&stock, &sold)) in self.bots.unsold_days[good as usize].iter_mut().zip(shelves) {
                *days = if stock >= lot && !sold { *days + 1 } else { 0 };
            }
        }
        for good in Good::ALL {
            let (lot, professions) = (self.lot(good), &self.bots.profession);
            let stock = self.goods.shops(good).iter().zip(professions).enumerate();
            let sellers: Vec<usize> = stock
                .filter(|&(bot, (&stock, &own))| stock >= lot && (own != good || !self.works_for_self(bot)))
                .map(|(bot, _)| bot)
                .collect();
            for bot in sellers {
                // Остатки от прошлой профессии и залежавшийся груз: распродажа, пока не купят.
                let is_leftover =
                    !self.is_trade_of(good, bot) || (self.is_cargo(good, bot) && self.is_cargo_stale(bot));
                if self.has_goods(good, bot) && is_leftover {
                    let price = self.price(good, bot) * (1.0 - self.config.pricing.max_step);
                    self.bots.price[good as usize][bot] = price.max(MIN_PRICE);
                    self.stop_sale_at_floor(good, bot)?;
                }
            }
        }
        match self.config.pricing.rule {
            PriceRule::Search => self.search_prices(earnings),
            PriceRule::Stock => self.follow_stock(earnings),
        }
        Ok(())
    }

    /// Дно распродажи. Когда вещь самому боту дороже новой цены, он оставляет её себе. Когда всё оставшееся
    /// не стоит и одного дня еды, продавать его незачем – он его выбрасывает. Еду он просто съест сам.
    fn stop_sale_at_floor(&mut self, good: Good, bot: usize) -> Result<(), SimError> {
        if !self.config.switches.leftover_floor || good == Good::Food {
            return Ok(());
        }
        let (price, quality) = (self.price(good, bot), self.goods.shop_quality(good, bot));
        let usual = self.budget(bot, self.config.market.daily_share);
        let shopper = Shopper { pace: self.pace(bot, usual) as f64, ..Shopper::plain(bot) };
        let stock = self.whole_lots(good, self.goods.shop(good, bot));
        let worthwhile = match good {
            Good::Tools => self.whole_lots(good, self.profitable_tools(bot, price)),
            Good::Phones if !self.is_ready_for_phone(bot) => 0,
            _ => self.worth_taking(good, &shopper, quality, price),
        };
        // Имущество разорившейся фирмы владелец себе не берёт: оно принадлежит её работникам.
        let kept = worthwhile.min(stock).min(self.whole_lots(good, self.own_shelf(good, bot)));
        if kept > 0 {
            self.discard_old_phone(good, bot)?;
            self.discard_old_things(good, bot, kept)?;
            self.goods.hand_over(good, bot, bot, kept)?;
            self.note_own_use(good, bot, kept, to_units(kept) * price);
        }
        let left = stock - kept;
        let is_worthless = left > 0 && to_units(left) * price < self.daily_food_cost(bot);
        if is_worthless {
            self.goods.lose(good, bot, left)?;
        }
        if self.is_cargo(good, bot) {
            let gone = if is_worthless { stock } else { kept };
            let cart = &mut self.bots.cart[bot];
            cart.written_off += to_units(gone) * cart.unit_paid - to_units(kept) * price;
        }
        Ok(())
    }

    /// Старое правило: каждый день цена меняется по остатку на складе.
    fn follow_stock(&mut self, earnings: &[Option<Earnings>; Good::COUNT]) {
        for bot in 0..self.bots.len() {
            let good = self.bots.profession[bot];
            if !self.works_for_self(bot) {
                continue;
            }
            // Если продавать было нечего, покупатели ничего о цене не сказали.
            if self.has_goods(good, bot) || self.bots.sold_today[good as usize][bot] {
                self.bots.price[good as usize][bot] = self.stock_price(bot, earnings);
            }
        }
    }

    /// Цена растёт, когда товара меньше целевого запаса, и падает, когда он залежался.
    fn stock_price(&self, bot: usize, earnings: &[Option<Earnings>; Good::COUNT]) -> f64 {
        let good = self.bots.profession[bot];
        let max_step = self.config.pricing.max_step;
        let target = self.config.pricing.stock.target_stock_days * self.business_output(bot);
        let gap = (target - to_units(self.goods.shop(good, bot))) / target;
        let step = (self.bots.price_speed[bot] * gap).clamp(-max_step, max_step);
        self.allowed_price(bot, self.price(good, bot) * (1.0 + step), earnings)
    }

    /// Обычно цена не ниже себестоимости, кроме распродажи залежалого и нужды в деньгах на еду.
    pub(crate) fn allowed_price(
        &self,
        bot: usize,
        mut wished: f64,
        earnings: &[Option<Earnings>; Good::COUNT],
    ) -> f64 {
        let good = self.product(bot);
        if self.config.switches.cost_floor {
            let floor = if good != self.bots.profession[bot] {
                // Торговец не продаёт дешевле, чем купил, пока его не прижмёт.
                if self.must_sell(good, bot) { 0.0 } else { self.bots.cart[bot].unit_paid }
            } else if !self.must_sell(good, bot) {
                self.unit_cost(bot, earnings)
            } else if self.config.switches.need_floor && !self.lies_stale(good, bot) {
                // Дешевле нет смысла: и распродав весь дневной выпуск, на еду не заработать.
                self.daily_food_cost(bot) / self.business_output(bot)
            } else {
                0.0
            };
            // Если себестоимость выросла, цена догоняет её не быстрее обычного шага.
            let highest = self.price(good, bot) * (1.0 + self.config.pricing.max_step);
            wished = wished.max(floor.min(highest));
        }
        wished.clamp(MIN_PRICE, MAX_PRICE)
    }

    /// Денег меньше, чем на `food_reserve_days` дней еды.
    fn lacks_food_money(&self, bot: usize) -> bool {
        (self.wealth(bot) as f64) < self.config.pricing.food_reserve_days * self.daily_food_cost(bot)
    }

    pub(crate) fn daily_food_cost(&self, bot: usize) -> f64 {
        self.config.consumption.food_per_day * self.local_price(Good::Food, bot)
    }

    /// Готовый товар давно не берут. Услуга не залёживается: завтра продаются уже другие места.
    pub(crate) fn lies_stale(&self, good: Good, bot: usize) -> bool {
        !good.is_service() && self.bots.unsold_days[good as usize][bot] >= self.stale_days(good)
    }

    /// Товар залежался или не хватает денег на еду: бот согласен продавать в убыток.
    fn must_sell(&self, good: Good, bot: usize) -> bool {
        self.lies_stale(good, bot) || self.lacks_food_money(bot)
    }

    /// Покупателей нет, и есть не на что: держаться за профессию больше незачем.
    pub(crate) fn is_ruined(&self, bot: usize) -> bool {
        self.lies_stale(self.product(bot), bot) && self.lacks_food_money(bot)
    }

    /// Износ инструментов, починка машин и труд за полный рабочий день на единицу выпуска.
    /// Труд стоит столько, сколько бот заработал бы в лучшей из других профессий.
    pub(crate) fn unit_cost(&self, bot: usize, earnings: &[Option<Earnings>; Good::COUNT]) -> f64 {
        let labor = Good::ALL
            .into_iter()
            .filter(|&other| other != self.bots.profession[bot])
            .filter_map(|other| {
                Some(self.expected_income(bot, other, self.known_earnings(bot, other, earnings)?))
            })
            .fold(0.0, f64::max);
        // На полке может лежать товар другого качества, чем бот делает сейчас.
        let on_shelf = self.goods.shop_quality(self.bots.profession[bot], bot) / self.bots.quality[bot];
        if self.has_firm(bot) {
            let wear: f64 =
                self.team(bot).map(|person| self.wear_cost(person, self.hands_time(person))).sum();
            return (wear + self.payroll(bot) + labor) / self.business_output(bot) * on_shelf;
        }
        (self.wear_cost(bot, 1.0) + labor) / self.full_output(bot) * on_shelf
    }

    /// Во сколько обходятся износ инструментов и починка машин за рабочий день.
    pub(crate) fn wear_cost(&self, bot: usize, labor: f64) -> f64 {
        if !self.config.switches.tool_wear || !self.bots.profession[bot].uses_tools() {
            return 0.0;
        }
        let price = self.local_price(Good::Tools, self.master_of(bot));
        let tools = to_units(self.goods.own(Good::Tools, bot));
        tools * self.config.production.tool_wear * labor * price + self.daily_repair(bot) * labor * price
    }
}

/// Одна минимальная денежная единица: ниже цена опуститься не может.
pub const MIN_PRICE: f64 = 1.0;
/// Предел, при котором цена заведомо помещается в `Money`.
const MAX_PRICE: f64 = 1e15;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Goods;
    use crate::config::default_config;
    use crate::goods::{UNIT, basics, to_qty};
    use crate::needs::Need;

    /// Мир, где у бота 0 запас на `stock_days` дней своего выпуска.
    fn world(stock_days: f64) -> World {
        let mut world = World::new(default_config()).unwrap();
        world.config.switches.cost_floor = false;
        world.config.pricing.rule = PriceRule::Stock;
        // Еда делится на любые доли, поэтому любой её запас можно продать.
        world.bots.profession[0] = Good::Food;
        world.goods = Goods::new(world.bots.len(), basics(0, 0, 1000));
        let stock = to_qty(world.full_output(0) * stock_days);
        world.goods.produce(world.bots.profession[0], 0, stock).unwrap();
        world
    }

    /// Во сколько раз изменится цена бота 0 за один пересмотр.
    fn change(world: &World, earnings: Option<Earnings>) -> f64 {
        world.stock_price(0, &[earnings; Good::COUNT]) / world.price(world.bots.profession[0], 0)
    }

    /// Доход, при котором себестоимость бота 0 равна `cost`.
    fn earnings_for_cost(world: &World, cost: f64) -> Option<Earnings> {
        let others = Good::ALL.into_iter().filter(|&good| good != world.bots.profession[0]);
        let talent = others.map(|good| world.bots.talent[good as usize][0]).fold(0.0, f64::max);
        let labor = cost * world.full_output(0) - world.wear_cost(0, 1.0);
        Some(Earnings { income: labor, strength: talent })
    }

    #[test]
    fn shortage_raises_price_and_surplus_lowers_it() {
        let target = default_config().pricing.stock.target_stock_days;
        assert!(change(&world(0.0), None) > 1.0);
        assert!((change(&world(target), None) - 1.0).abs() < 0.001);
        assert!(change(&world(target * 2.0), None) < 1.0);
    }

    /// Нищий продаёт дешевле себестоимости, но не дешевле, чем нужно, чтобы дневной выпуск кормил его день.
    /// Иначе цена, которую годами снижают без покупателей, доходит до минимальной единицы и там застревает.
    #[test]
    fn need_for_food_money_does_not_push_price_to_dust() {
        let price = |rule: bool, wished: f64, stale: bool| {
            let mut world = world(5.0);
            (world.config.switches.cost_floor, world.config.switches.need_floor) = (true, rule);
            let money = world.money(0);
            world.ledger.transfer(world.bots.accounts[0], world.bots.accounts[1], money).unwrap();
            let floor = world.daily_food_cost(0) / world.full_output(0);
            world.bots.price[Good::Food as usize][0] = floor;
            if stale {
                world.bots.unsold_days[Good::Food as usize][0] = 10_000;
            }
            // Себестоимость заведомо выше: нищего она не держит.
            let earnings = [Some(Earnings { income: 1e9, strength: 1.0 }); Good::COUNT];
            world.allowed_price(0, floor * wished, &earnings) / floor
        };
        assert!((price(true, 0.5, false) - 1.0).abs() < 1e-9);
        assert!((price(true, 1.5, false) - 1.5).abs() < 1e-9, "выше – как решил сам");
        assert!((price(false, 0.5, false) - 0.5).abs() < 1e-9, "без правила дна нет");
        assert!((price(true, 0.5, true) - 0.5).abs() < 1e-9, "залежалое по-прежнему распродают");
    }

    /// Иначе бот, который всё забирает себе, поднимал бы цену без единого покупателя.
    #[test]
    fn price_stays_when_there_was_nothing_to_sell() {
        let mut world = world(0.0);
        let good = world.bots.profession[0];
        let before = world.price(good, 0);
        let earnings = world.earnings();
        world.update_prices(&earnings).unwrap();
        assert_eq!(world.price(good, 0), before);

        world.bots.sold_today[good as usize][0] = true;
        world.update_prices(&earnings).unwrap();
        assert!(world.price(good, 0) > before, "всё распродано");
    }

    #[test]
    fn unsold_days_count_from_last_sale() {
        let mut world = world(5.0);
        let good = world.bots.profession[0];
        let earnings = world.earnings();
        world.update_prices(&earnings).unwrap();
        world.update_prices(&earnings).unwrap();
        assert_eq!(world.bots.unsold_days[good as usize][0], 2);
        world.bots.sold_today[good as usize][0] = true;
        world.update_prices(&earnings).unwrap();
        assert_eq!(world.bots.unsold_days[good as usize][0], 0);
    }

    #[test]
    fn price_step_is_limited_and_speed_is_personal() {
        let mut world = world(1000.0);
        let max_step = world.config.pricing.max_step;
        assert!((change(&world, None) - (1.0 - max_step)).abs() < 1e-9);
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.bots.price_speed[0] = 0.01;
        let slow = change(&world, None);
        world.bots.price_speed[0] = 0.03;
        assert!(change(&world, None) > slow);
    }

    /// Одинаковая реакция у всех раскачивала бы цены синхронно.
    #[test]
    fn bots_react_at_different_speeds() {
        let mut world = world(0.0);
        let pricing = world.config.pricing.stock.clone();
        let speeds = &world.bots.price_speed;
        assert!(speeds.iter().all(|speed| (pricing.min_speed..=pricing.max_speed).contains(speed)));
        let spread = |from: f64, to: f64| {
            let width = pricing.max_speed - pricing.min_speed;
            let range = pricing.min_speed + from * width..pricing.min_speed + to * width;
            speeds.iter().filter(|&speed| range.contains(speed)).count()
        };
        assert!(spread(0.0, 0.2) > 150 && spread(0.4, 0.6) > 150 && spread(0.8, 1.0) > 150);

        // Два одинаковых бота с разной скоростью: на пустом складе быстрый поднимает цену сильнее.
        let good = world.bots.profession[0];
        world.bots.profession[1] = good;
        world.bots.price_speed[..2].copy_from_slice(&[0.01, 0.04]);
        world.bots.sold_today[good as usize][..2].fill(true);
        let earnings = world.earnings();
        world.update_prices(&earnings).unwrap();
        assert!(world.price(good, 1) > world.price(good, 0));
    }

    /// Сначала обычное среднее, потом доход забывает старое за `income_days` дней.
    #[test]
    fn income_is_averaged_over_recent_days() {
        let mut world = world(0.0);
        world.config.pricing.income_days = 10;
        let mut live = |days: u32, income: f64| {
            for _ in 0..days {
                world.bots.income_today.fill(income);
                world.update_incomes();
            }
            world.bots.income[0]
        };
        assert_eq!(live(1, 100.0), 100.0);
        assert!((live(3, 200.0) - 175.0).abs() < 1e-9);
        live(200, 100.0);
        assert!((live(1, 200.0) - 110.0).abs() < 1e-6, "новый день весит 1/10");
    }

    #[test]
    fn price_does_not_fall_below_cost() {
        let mut world = world(1000.0);
        world.config.switches.cost_floor = true;
        let price = world.price(world.bots.profession[0], 0);
        let earnings = earnings_for_cost(&world, price * 0.99);
        assert!((change(&world, earnings) - 0.99).abs() < 1e-9);
        // Себестоимость резко выросла: цена догоняет её постепенно.
        let earnings = earnings_for_cost(&world, price * 5.0);
        assert!((change(&world, earnings) - 1.0 - world.config.pricing.max_step).abs() < 1e-9);

        world.config.switches.cost_floor = false;
        assert!(change(&world, earnings) < 1.0);
    }

    /// Бывший портной с десятью вещами и пустым гардеробом: дешевле, чем они нужны ему самому, он их не отдаёт.
    #[test]
    fn leftovers_are_not_sold_below_their_worth_to_the_owner() {
        let after = |rule: bool, wardrobe: i64, price: f64| {
            let mut world = World::new(default_config()).unwrap();
            world.config.switches.leftover_floor = rule;
            let good = Good::Clothes;
            world.goods = Goods::new(world.bots.len(), basics(0, wardrobe * UNIT, 0));
            world.goods.produce(good, 0, 10 * UNIT).unwrap();
            world.bots.satisfaction[Need::Food as usize].fill(1.0);
            world.bots.profession[0] = Good::Food;
            world.bots.price[good as usize][0] = price;
            world.update_prices(&[None; Good::COUNT]).unwrap();
            world.goods.verify().unwrap();
            let lost = world.goods.flows(good).lost;
            (world.goods.own(good, 0) - wardrobe * UNIT, world.goods.shop(good, 0), lost)
        };
        let usual = default_config().goods.clothes.initial_price;
        assert_eq!(after(false, 0, usual / 10.0), (0, 10 * UNIT, 0), "без правила распродажа идёт дальше");
        assert_eq!(after(true, 0, usual * 10.0), (0, 10 * UNIT, 0), "пока дорого, выгоднее продать");
        assert_eq!(after(true, 0, usual / 10.0), (10 * UNIT, 0, 0), "дёшево – оставил себе");
        // Гардероб полон, и вещи не лучше прежних: себе они не нужны.
        assert_eq!(after(true, 100, usual / 10.0), (0, 10 * UNIT, 0), "ещё есть что выручить");
        assert_eq!(after(true, 100, 1.0), (0, 0, 10 * UNIT), "всё вместе дешевле дня еды – выбросил");
    }

    #[test]
    fn stale_goods_and_poverty_allow_selling_at_a_loss() {
        let mut stale = world(1000.0);
        stale.config.switches.cost_floor = true;
        let good = stale.bots.profession[0];
        let mut poor = stale.clone();
        let earnings = earnings_for_cost(&stale, stale.price(good, 0));
        assert!(change(&stale, earnings) >= 1.0 - 1e-9);

        stale.bots.unsold_days[good as usize][0] = stale.config.pricing.stale_days;
        assert!(change(&stale, earnings) < 1.0);

        poor.ledger.transfer(poor.bots.accounts[0], poor.bots.accounts[1], poor.money(0)).unwrap();
        assert!(change(&poor, earnings) < 1.0);
    }

    #[test]
    fn cost_includes_wear_and_best_alternative() {
        let world = world(0.0);
        let profession = world.bots.profession[0];
        let mut earnings = Good::ALL.map(|_| Some(Earnings { income: 0.0, strength: 1.0 }));
        let wear = world.wear_cost(0, 1.0) / world.full_output(0);
        assert!(wear > 0.0 && (world.unit_cost(0, &earnings) - wear).abs() < 1e-9);

        // Доход в своей профессии не важен, в другой – учитывается вместе с талантом.
        earnings[profession as usize] = Some(Earnings { income: 9e9, strength: 1.0 });
        assert!((world.unit_cost(0, &earnings) - wear).abs() < 1e-9);
        let other = Good::ALL.into_iter().find(|&good| good != profession).unwrap();
        earnings[other as usize] = Some(Earnings { income: 700.0, strength: 0.5 });
        let expected = 700.0 * world.bots.talent[other as usize][0] / 0.5 / world.full_output(0);
        assert!((world.unit_cost(0, &earnings) - wear - expected).abs() < 1e-9);
    }
}
