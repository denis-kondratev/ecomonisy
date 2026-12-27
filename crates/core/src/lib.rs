//! Ядро симуляции: модель и правила. Без ввода-вывода, времени и графики.

mod bankruptcy;
mod bots;
mod budget;
mod career;
mod choice;
pub mod config;
pub mod error;
mod firms;
mod goals;
pub mod goods;
mod growth;
mod hiring;
mod home;
mod idle;
pub mod ledger;
mod lessons;
mod level;
mod market;
pub mod math;
mod medicine;
mod needs;
mod phones;
mod pricing;
mod production;
mod reserve;
pub mod rng;
mod search;
mod social;
pub mod stats;
mod traders;
mod villages;
mod work_trial;
pub mod world;

pub use config::{ConfigError, WorldConfig};
pub use error::SimError;
pub use firms::{Closure, ClosureReason, Departure, DepartureReason, FirmView, Hire};
pub use goods::{Good, Goods, GoodsError, Place, Qty};
pub use hiring::{HiringBarrier, NewcomerCase};
pub use idle::SpendingStop;
pub use ledger::{AccountId, COIN, Ledger, LedgerError, Money};
pub use level::{Hold, LOWEST_CEILING, TOP_LEVEL};
pub use market::{Meetings, Purchase};
pub use phones::{PhoneBarrier, PhoneReason};
pub use pricing::MIN_PRICE;
pub use social::live_nearby;
pub use stats::{
    FirmStats, GoodStats, HomeStats, PriceSpread, QualityStats, Stats, TRAIT_GROUPS, Tier, TradeStats,
    TraitStats, WEALTH_GROUPS,
};
pub use traders::{CartView, Trip};
pub use world::{BotView, DAYS_PER_MONTH, DAYS_PER_YEAR, Recovery, World};
