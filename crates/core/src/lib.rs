//! Ядро симуляции: модель и правила. Без ввода-вывода, времени и графики.

pub mod config;
pub mod ledger;
pub mod math;
pub mod rng;
pub mod stats;
pub mod world;

pub use config::{ConfigError, WorldConfig};
pub use ledger::{AccountId, Ledger, LedgerError, Money};
pub use stats::Stats;
pub use world::{DAYS_PER_MONTH, DAYS_PER_YEAR, World};
