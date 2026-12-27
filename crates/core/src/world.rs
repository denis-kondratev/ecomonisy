use std::cell::Cell;

use serde::{Deserialize, Serialize};

use crate::bots::Bots;
use crate::firms::{Closure, Departure, FirmView, Hire};
use crate::goods::{Qty, to_qty, to_units};
use crate::market::{Meetings, Purchase, Sales};
use crate::pricing::Earnings;
use crate::rng::{Purpose, Rng};
use crate::stats::MonthTotals;
use crate::traders::{CartView, Trip};
use crate::villages::Villages;
use crate::{ConfigError, Good, Goods, Ledger, Money, SimError, WorldConfig};

pub const DAYS_PER_MONTH: u32 = 30;
pub const DAYS_PER_YEAR: u32 = 12 * DAYS_PER_MONTH;

/// Полное состояние мира. `clone()` – это и есть «Развилка».
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    pub(crate) config: WorldConfig,
    pub(crate) day: u32,
    pub(crate) ledger: Ledger,
    pub(crate) goods: Goods,
    pub(crate) bots: Bots,
    /// Последняя средняя цена единицы каждого товара.
    pub(crate) market_price: [f64; Good::COUNT],
    /// Среднее качество, к которому относится эта цена.
    pub(crate) market_quality: [f64; Good::COUNT],
    /// Сегодняшние покупки. На завтра не влияют, поэтому в отпечаток не входят.
    #[serde(skip)]
    pub(crate) purchases: Vec<Purchase>,
    /// Своё, взятое сегодня себе: покупатель и продавец – один бот, цена – та, по которой он это оценил.
    #[serde(skip)]
    pub(crate) own_uses: Vec<Purchase>,
    /// Сегодняшние покупки торговцев на перепродажу. В показатели мира они не входят.
    #[serde(skip)]
    pub(crate) resales: Vec<Purchase>,
    /// Рейсы, которые закончились сегодня. Только для отчётов.
    #[serde(skip)]
    pub(crate) trips: Vec<Trip>,
    /// Сегодняшние встречи покупателей с продавцами. Только для отчётов.
    #[serde(skip)]
    pub(crate) meetings: [Meetings; Good::COUNT],
    /// Фирмы, которых сегодня не стало. Только для отчётов.
    #[serde(skip)]
    pub(crate) closures: Vec<Closure>,
    /// Кого сегодня наняли и кто ушёл из фирм. Только для отчётов.
    #[serde(skip)]
    pub(crate) hires: Vec<Hire>,
    #[serde(skip)]
    pub(crate) departures: Vec<Departure>,
    pub(crate) villages: Villages,
    /// Чем живут профессии в каждом селе, по сегодняшнему вечеру. Считается заново каждый день.
    #[serde(skip)]
    pub(crate) village_earnings: Vec<[Option<Earnings>; Good::COUNT]>,
    pub(crate) sales_today: [Sales; Good::COUNT],
    pub(crate) month: MonthTotals,
    /// Инструменты бота и во сколько раз они увеличивают выпуск. Только чтобы не считать степень заново.
    #[serde(skip)]
    pub(crate) known_capital: Vec<Cell<(Qty, f64)>>,
    /// Та же степень по числу инструментов: у разных ботов и в разные дни оно часто совпадает. `NaN` – ещё не считали.
    #[serde(skip)]
    pub(crate) capital_table: Vec<Cell<f64>>,
    /// То же для степени от доли рабочего дня.
    #[serde(skip)]
    pub(crate) known_labor: Vec<Cell<(f64, f64)>>,
    /// Настройки, для которых посчитаны эти степени.
    #[serde(skip)]
    known_for: [f64; 3],
}

/// До 64 инструментов у бота, счёт – в тысячных.
const CAPITAL_TABLE: usize = 1 << 16;

/// Болезнь за день, в долях полной тяжести.
#[derive(Clone, Copy, Debug)]
pub struct Recovery {
    /// Осталось к вечеру.
    pub illness: f64,
    /// Снял врач.
    pub cured: f64,
    /// Прошло само.
    pub rested: f64,
}

/// Что видно об одном боте снаружи.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct BotView {
    pub profession: Good,
    pub resolve: f64,
    pub ambition: f64,
    pub envy: f64,
    pub frugality: f64,
    pub money: Money,
    pub income_today: f64,
    /// Средний дневной доход за последнее время, по которому бот судит о своём деле.
    pub income: f64,
    /// Сделано сегодня в своей профессии, у артиста – проданные билеты.
    pub output_today: f64,
    /// Есть ли работающий телефон.
    pub has_phone: bool,
    /// Талант, опыт, машины и охват в нынешней профессии.
    pub talent: f64,
    pub skill: f64,
    pub machines: u32,
    pub reach: f64,
    /// Сколько раз бот менял профессию.
    pub career_changes: u32,
    /// Какого качества вещи бот делает и раз в сколько дней выступает, если он артист.
    pub quality: f64,
    pub show_every: u32,
    /// Качество работающего телефона, 0 – телефона нет.
    pub phone_quality: f64,
    /// Размер дома в единицах работы строителя, мебель в штуках и её среднее качество, 0 – мебели нет.
    pub home: f64,
    pub furniture: f64,
    pub furniture_quality: f64,
    /// Личный потолок, уровень жизни сейчас и желаемый уровень на сегодня.
    pub ceiling: f64,
    pub level: f64,
    pub desired_level: f64,
    /// Насколько закрыт запас денег, от 0 до 1, и сколько бот обычно тратит за день на необходимое.
    pub reserve_closed: f64,
    pub essential_spending: f64,
    /// Тяжесть болезни от 0 до 1. Сколько её сегодня снял врач и сколько прошло само.
    pub illness: f64,
    pub cured_today: f64,
    pub rested_today: f64,
    /// Село, где стоит дом, и село, где бот сейчас. В дороге – то, из которого он выехал.
    pub home_village: usize,
    pub village: usize,
    /// Повозка, если бот торгует или ещё не вернулся из последнего рейса.
    pub cart: Option<CartView>,
    pub risk: f64,
    /// У кого бот работает и сколько зарабатывает за здоровый день.
    pub employer: Option<usize>,
    pub wage: f64,
    pub jobless: bool,
    /// Фирма, которой бот владеет.
    pub firm: Option<FirmView>,
}

impl World {
    pub fn new(config: WorldConfig) -> Result<Self, ConfigError> {
        config.validate()?;
        let mut ledger = Ledger::default();
        let mut accounts = Vec::with_capacity(config.population as usize);
        for bot in 0..config.population {
            let account = ledger.open_account();
            let shift = Rng::new(u64::from(config.seed), 0, bot, Purpose::InitialMoney).normal();
            let money = config.initial_money.mean as f64 + shift * config.initial_money.deviation as f64;
            ledger
                .issue(account, money.round().max(0.0) as Money)
                .expect("границы настроек исключают переполнение");
            accounts.push(account);
        }
        let initial = Good::ALL.map(|good| match good {
            Good::Housing if !config.switches.housing => 0,
            Good::Furniture if !config.switches.furniture => 0,
            _ => to_qty(config.initial_goods.get(good)),
        });
        let goods = Goods::new(accounts.len(), initial);
        // Счёт заводят заранее: пока фирмы нет, он пуст.
        let firms = if config.switches.firms { config.population } else { 0 };
        let firm_accounts = (0..firms).map(|_| ledger.open_account()).collect();
        let bots = Bots::new(&config, accounts, firm_accounts);
        let villages = Villages::new(&config);
        let market_price = Good::ALL.map(|good| config.goods.get(good).initial_price);
        Ok(Self {
            config,
            day: 0,
            ledger,
            goods,
            bots,
            market_price,
            market_quality: [1.0; Good::COUNT],
            purchases: Vec::new(),
            own_uses: Vec::new(),
            resales: Vec::new(),
            trips: Vec::new(),
            meetings: Default::default(),
            closures: Vec::new(),
            hires: Vec::new(),
            departures: Vec::new(),
            villages,
            village_earnings: Vec::new(),
            sales_today: Default::default(),
            month: MonthTotals::default(),
            known_capital: Vec::new(),
            capital_table: Vec::new(),
            known_labor: Vec::new(),
            known_for: [f64::NAN; 3],
        })
    }

    /// Проживает один день. Ошибка означает, что деньги или товары не сходятся.
    pub fn step(&mut self) -> Result<(), SimError> {
        self.day += 1;
        self.goods.start_day();
        self.trips.clear();
        self.closures.clear();
        self.hires.clear();
        self.departures.clear();
        // Прошлые ответы верны, пока не изменились сами настройки: степени от них зависят.
        let powers = (self.config.production.capital_exponent, self.config.production.bare_hands);
        let powers = [powers.0, powers.1, self.config.production.labor_exponent];
        if self.known_for != powers {
            self.known_for = powers;
            self.known_capital = vec![Cell::new((-1, 0.0)); self.bots.len()];
            self.capital_table = vec![Cell::new(f64::NAN); CAPITAL_TABLE];
            self.known_labor = vec![Cell::new((1.0, 1.0)); self.bots.len()];
        }
        self.start_month_if_needed();
        self.review_desires();
        self.fall_ill();
        self.produce()?;
        self.own_uses.clear();
        self.take_own_food()?;
        self.spread_news();
        self.consider_phones();
        self.trade()?;
        self.finish_hired_work()?;
        self.consume()?;
        self.recover()?;
        self.note_essential_spending();
        self.update_incomes();
        let earnings = self.earnings();
        self.village_earnings = self.count_village_earnings();
        self.update_prices(&earnings)?;
        self.review_work();
        self.close_services()?;
        self.practise();
        self.learn()?;
        self.spread_fame();
        self.continue_training();
        let vacancies = self.vacancies();
        self.reconsider_professions(&earnings, &vacancies)?;
        self.run_firms(&vacancies)?;
        self.review_goals();
        self.review_machines();
        self.drive_carts();
        self.record_day();
        self.ledger.verify()?;
        self.goods.verify()?;
        Ok(())
    }

    pub fn day(&self) -> u32 {
        self.day
    }

    /// Записывает взятое у себя: в деньгах и продажах его не видно.
    pub(crate) fn note_own_use(&mut self, good: Good, bot: usize, qty: Qty, value: f64) {
        if qty > 0 {
            let (quality, fifth) = (self.goods.shop_quality(good, bot), self.month.fifth_of(bot));
            let cost = value.ceil() as Money;
            let village = self.bots.village[bot];
            self.own_uses.push(Purchase {
                good,
                buyer: bot,
                seller: bot,
                qty,
                cost,
                quality,
                fifth,
                from: village,
                to: village,
                road: 0.0,
            });
        }
    }

    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    pub fn goods(&self) -> &Goods {
        &self.goods
    }

    /// Последняя средняя цена единицы товара.
    pub fn market_price(&self, good: Good) -> f64 {
        self.market_price[good as usize]
    }

    /// Что сегодня купили у других ботов.
    pub fn purchases(&self) -> &[Purchase] {
        &self.purchases
    }

    /// Что сегодня купили торговцы, чтобы перепродать.
    pub fn resales(&self) -> &[Purchase] {
        &self.resales
    }

    /// Что сегодня взяли себе из своего товара. Денег за это никто не платил.
    pub fn own_uses(&self) -> &[Purchase] {
        &self.own_uses
    }

    pub fn bot(&self, bot: usize) -> BotView {
        let bots = &self.bots;
        let furniture = self.goods.own(Good::Furniture, bot);
        BotView {
            profession: bots.profession[bot],
            resolve: bots.resolve[bot],
            ambition: bots.ambition[bot],
            envy: bots.envy[bot],
            frugality: bots.frugality[bot],
            ceiling: bots.ceiling[bot],
            level: self.level(bot),
            desired_level: bots.desired_level[bot],
            reserve_closed: self.reserve_closed(bot),
            essential_spending: bots.essential_spending[bot],
            money: self.money(bot),
            income_today: bots.income_today[bot],
            income: bots.income[bot],
            output_today: to_units(if bots.profession[bot].is_service() {
                bots.taken_today[bot]
            } else {
                bots.made_today[bot]
            }),
            has_phone: self.has_phone(bot),
            talent: bots.talent[bots.profession[bot] as usize][bot],
            skill: bots.skill[bots.profession[bot] as usize][bot],
            machines: self.machines(bot),
            reach: bots.reach[bot],
            career_changes: bots.career_changes[bot],
            quality: bots.quality[bot],
            show_every: bots.show_every[bot],
            phone_quality: if self.has_phone(bot) { bots.phone_quality[bot] } else { 0.0 },
            home: self.home_size(bot),
            furniture: to_units(furniture),
            furniture_quality: if furniture > 0 { self.goods.own_quality(Good::Furniture, bot) } else { 0.0 },
            illness: bots.illness[bot],
            cured_today: bots.cured_today[bot],
            rested_today: bots.rested_today[bot],
            home_village: self.home_village(bot),
            village: self.village(bot),
            cart: self.cart(bot),
            risk: bots.risk[bot],
            employer: self.employer(bot),
            wage: if bots.employer[bot].is_some() { self.daily_wage(bot) } else { 0.0 },
            jobless: self.is_jobless(bot),
            firm: self.firm_view(bot),
        }
    }

    pub fn income_today(&self, bot: usize) -> f64 {
        self.bots.income_today[bot]
    }

    /// Сколько единиц товара бот сделал сегодня в своей профессии, даже если их никто не взял.
    pub fn made_today(&self, bot: usize) -> f64 {
        to_units(self.bots.made_today[bot])
    }

    /// Номера знакомых бота.
    pub fn friends(&self, bot: usize) -> &[u32] {
        &self.bots.friends[bot]
    }

    pub fn bot_professions(&self) -> &[Good] {
        &self.bots.profession
    }

    pub fn bot_talents(&self, profession: Good) -> &[f64] {
        &self.bots.talent[profession as usize]
    }

    /// Есть ли товар в этом мире сегодня. Без него нет и профессии.
    pub fn is_available(&self, good: Good) -> bool {
        match good {
            Good::Food | Good::Clothes | Good::Tools => true,
            Good::Shows => self.config.switches.entertainment,
            Good::Phones => self.config.switches.phones && self.day >= self.config.phones.available_from,
            Good::Housing => self.config.switches.housing,
            Good::Furniture => self.config.switches.housing && self.config.switches.furniture,
            Good::Medicine => self.config.switches.medicine,
            // Без опыта учить нечему.
            Good::Lessons => self.config.switches.lessons && self.config.switches.skill,
            Good::Trade => self.config.switches.traders,
        }
    }

    /// Случайность сегодняшнего дня для одного бота.
    pub(crate) fn rng(&self, bot: usize, purpose: Purpose) -> Rng {
        Rng::new(u64::from(self.config.seed), self.day, bot as u32, purpose)
    }

    pub(crate) fn money(&self, bot: usize) -> Money {
        self.ledger.balances()[self.bots.accounts[bot].0 as usize]
    }

    pub fn bot_money(&self) -> Vec<Money> {
        (0..self.bots.len()).map(|bot| self.money(bot)).collect()
    }

    /// Что стало сегодня с болезнью бота.
    pub fn recovery(&self, bot: usize) -> Recovery {
        Recovery {
            illness: self.bots.illness[bot],
            cured: self.bots.cured_today[bot],
            rested: self.bots.rested_today[bot],
        }
    }

    /// Пятая часть ботов по деньгам на начало месяца, к которой относится бот: 0 – беднейшие.
    pub fn wealth_fifth(&self, bot: usize) -> usize {
        usize::from(self.month.fifth_of(bot))
    }

    /// Отпечаток полного состояния (FNV-1a): совпал – миры одинаковы.
    pub fn fingerprint(&self) -> u64 {
        let state = serde_json::to_vec(self).expect("состояние всегда сериализуется");
        state.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{PriceRule, default_config, mixed_config};
    use crate::goods::UNIT;
    use crate::goods::basics;
    use crate::needs::Need;

    /// Производство → рынок → потребление → пересмотр цен: еда, сделанная сегодня,
    /// сегодня же продана по вчерашней цене и съедена.
    #[test]
    fn day_goes_from_production_to_market_to_consumption() {
        let mut world = World::new(mixed_config()).unwrap();
        // По этому правилу цену меняют в первый же день.
        world.config.pricing.rule = PriceRule::Stock;
        world.goods = Goods::new(world.bots.len(), basics(0, 0, 8 * UNIT));
        world.bots.satisfaction[Need::Food as usize].fill(0.0);
        world.step().unwrap();
        let flows = world.goods.flows(Good::Food);
        assert!(flows.produced > 0 && flows.consumed > 0, "{flows:?}");
        let buyers = (0..world.bots.len()).filter(|&bot| world.bots.profession[bot] != Good::Food);
        let fed = buyers.filter(|&bot| world.bots.satisfaction[Need::Food as usize][bot] > 0.0).count();
        assert!(fed > 0, "купленное сегодня съедено сегодня");
        let start = world.config.goods.food.initial_price;
        assert!((world.market_price[Good::Food as usize] / start - 1.0).abs() < 0.01, "старая цена");
        let raised = world.bots.price[Good::Food as usize].iter().any(|&price| price > start);
        assert!(raised, "цены пересмотрены после торговли");
    }

    /// Фермер с дневным запасом на складе оставляет его себе, хотя покупатели голодны.
    #[test]
    fn farmer_eats_before_selling() {
        let mut world = World::new(default_config()).unwrap();
        world.config.goods.food.output = 0.1;
        world.goods = Goods::new(world.bots.len(), [0; Good::COUNT]);
        world.step().unwrap();
        assert!(world.goods.flows(Good::Food).produced > 0);
        assert_eq!(world.sales_today[Good::Food as usize].qty, 0);
    }
}
