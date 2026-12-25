use serde::{Deserialize, Serialize};

use crate::bots::Bots;
use crate::goods::to_qty;
use crate::market::Sales;
use crate::rng::{Purpose, Rng};
use crate::stats::MonthTotals;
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
    pub(crate) sales_today: [Sales; Good::COUNT],
    pub(crate) month: MonthTotals,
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
        let initial = Good::ALL.map(|good| to_qty(*config.initial_goods.get(good)));
        let goods = Goods::new(accounts.len(), initial);
        let bots = Bots::new(&config, accounts);
        let market_price = Good::ALL.map(|good| config.goods.get(good).initial_price);
        Ok(Self {
            config,
            day: 0,
            ledger,
            goods,
            bots,
            market_price,
            sales_today: Default::default(),
            month: MonthTotals::default(),
        })
    }

    /// Проживает один день. Ошибка означает, что деньги или товары не сходятся.
    pub fn step(&mut self) -> Result<(), SimError> {
        self.day += 1;
        self.goods.start_day();
        self.start_month_if_needed();
        self.produce()?;
        self.take_own_goods()?;
        self.trade()?;
        self.consume()?;
        self.update_incomes();
        let earnings = self.earnings();
        self.update_prices(&earnings);
        self.continue_training();
        self.reconsider_professions(&earnings);
        self.record_day();
        self.ledger.verify()?;
        self.goods.verify()?;
        Ok(())
    }

    pub fn day(&self) -> u32 {
        self.day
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

    pub fn bot_professions(&self) -> &[Good] {
        &self.bots.profession
    }

    pub fn bot_talents(&self, profession: Good) -> &[f64] {
        &self.bots.talent[profession as usize]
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

    /// Отпечаток полного состояния (FNV-1a): совпал – миры одинаковы.
    pub fn fingerprint(&self) -> u64 {
        let state = serde_json::to_vec(self).expect("состояние всегда сериализуется");
        state.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        })
    }
}
