use std::fmt;

use serde::{Deserialize, Serialize};

use crate::Money;

/// Параметры мира. Опечатка в имени поля – ошибка, а не тихое значение по умолчанию.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldConfig {
    pub seed: u32,
    pub population: u32,
    pub initial_money: InitialMoney,
}

/// Стартовые деньги бота: колоколообразное распределение, не ниже нуля.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialMoney {
    pub mean: Money,
    pub deviation: Money,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigError(String);

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ошибка в настройках: {}", self.0)
    }
}

impl std::error::Error for ConfigError {}

const MAX_POPULATION: u32 = 1_000_000;
const MAX_INITIAL_MONEY: Money = 1_000_000_000_000;

impl WorldConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(|e| ConfigError(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        if !(1..=MAX_POPULATION).contains(&self.population) {
            return Err(ConfigError(format!("population должно быть от 1 до {MAX_POPULATION}")));
        }
        for (name, value) in [("mean", self.initial_money.mean), ("deviation", self.initial_money.deviation)]
        {
            if !(0..=MAX_INITIAL_MONEY).contains(&value) {
                return Err(ConfigError(format!(
                    "initial_money.{name} должно быть от 0 до {MAX_INITIAL_MONEY}"
                )));
            }
        }
        Ok(())
    }
}
