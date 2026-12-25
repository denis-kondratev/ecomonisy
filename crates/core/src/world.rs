use serde::{Deserialize, Serialize};

use crate::rng::{Purpose, Rng};
use crate::stats::gini;
use crate::{AccountId, ConfigError, Ledger, LedgerError, Money, Stats, WorldConfig};

pub const DAYS_PER_MONTH: u32 = 30;
pub const DAYS_PER_YEAR: u32 = 12 * DAYS_PER_MONTH;

/// Полное состояние мира. `clone()` – это и есть «Развилка».
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct World {
    config: WorldConfig,
    day: u32,
    ledger: Ledger,
    /// Данные ботов лежат в отдельных массивах, индекс – номер бота.
    bot_accounts: Vec<AccountId>,
}

impl World {
    pub fn new(config: WorldConfig) -> Result<Self, ConfigError> {
        config.validate()?;
        let mut ledger = Ledger::default();
        let mut bot_accounts = Vec::with_capacity(config.population as usize);
        for bot in 0..config.population {
            let account = ledger.open_account();
            let shift = Rng::new(u64::from(config.seed), 0, bot, Purpose::InitialMoney).normal();
            let money = config.initial_money.mean as f64 + shift * config.initial_money.deviation as f64;
            ledger
                .issue(account, money.round().max(0.0) as Money)
                .expect("границы настроек исключают переполнение");
            bot_accounts.push(account);
        }
        Ok(Self { config, day: 0, ledger, bot_accounts })
    }

    /// Проживает один день. Ошибка означает нарушение денежной проверки.
    pub fn step(&mut self) -> Result<(), LedgerError> {
        self.day += 1;
        // Этап 1: производство → рынок → потребление → пересмотр цен.
        self.ledger.verify()
    }

    pub fn day(&self) -> u32 {
        self.day
    }

    pub fn config(&self) -> &WorldConfig {
        &self.config
    }

    pub fn bot_money(&self) -> Vec<Money> {
        self.bot_accounts.iter().map(|id| self.ledger.balances()[id.0 as usize]).collect()
    }

    pub fn stats(&self) -> Stats {
        Stats { day: self.day, money_supply: self.ledger.issued(), money_gini: gini(&self.bot_money()) }
    }

    /// Отпечаток полного состояния (FNV-1a): совпал – миры одинаковы.
    pub fn fingerprint(&self) -> u64 {
        let state = serde_json::to_vec(self).expect("состояние всегда сериализуется");
        state.iter().fold(0xCBF2_9CE4_8422_2325, |hash, &byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01B3)
        })
    }
}
