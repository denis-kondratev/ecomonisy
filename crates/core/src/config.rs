use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Good, Money};

/// Параметры мира. Опечатка в имени поля – ошибка, а не тихое значение по умолчанию.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldConfig {
    pub seed: u32,
    pub population: u32,
    pub initial_money: InitialMoney,
    pub initial_goods: InitialGoods,
    pub talent: Talent,
    pub goods: PerGood<GoodConfig>,
}

/// Стартовые деньги бота: колоколообразное распределение, не ниже нуля.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialMoney {
    pub mean: Money,
    pub deviation: Money,
}

/// Стартовые личные запасы бота, в единицах товара.
pub type InitialGoods = PerGood<f64>;

/// Талант – множитель выпуска: колоколообразное распределение, не ниже `min`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Talent {
    pub mean: f64,
    pub deviation: f64,
    pub min: f64,
}

/// Значение для каждого товара.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerGood<T> {
    pub food: T,
    pub clothes: T,
    pub tools: T,
}

impl<T> PerGood<T> {
    pub fn get(&self, good: Good) -> &T {
        match good {
            Good::Food => &self.food,
            Good::Clothes => &self.clothes,
            Good::Tools => &self.tools,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoodConfig {
    /// Доля ботов этой профессии на старте.
    pub initial_share: f64,
    /// Рецепт: сырьё на единицу товара.
    pub inputs: Vec<RecipeInput>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeInput {
    pub good: Good,
    pub amount: f64,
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
const MAX_UNITS: f64 = 1_000_000.0;
const MAX_TALENT: f64 = 100.0;

impl WorldConfig {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        let config: Self = toml::from_str(text).map_err(|e| ConfigError(e.to_string()))?;
        config.validate()?;
        Ok(config)
    }

    pub fn validate(&self) -> Result<(), ConfigError> {
        check("population", self.population, 1, MAX_POPULATION)?;
        check("initial_money.mean", self.initial_money.mean, 0, MAX_INITIAL_MONEY)?;
        check("initial_money.deviation", self.initial_money.deviation, 0, MAX_INITIAL_MONEY)?;
        check("talent.min", self.talent.min, 0.01, MAX_TALENT)?;
        check("talent.mean", self.talent.mean, self.talent.min, MAX_TALENT)?;
        check("talent.deviation", self.talent.deviation, 0.0, MAX_TALENT)?;
        for good in Good::ALL {
            let key = good.key();
            check(&format!("initial_goods.{key}"), *self.initial_goods.get(good), 0.0, MAX_UNITS)?;
            let config = self.goods.get(good);
            check(&format!("goods.{key}.initial_share"), config.initial_share, 0.0, 1.0)?;
            if !config.inputs.is_empty() {
                return Err(ConfigError(format!(
                    "goods.{key}.inputs: сырьё пока не поддерживается, список должен быть пустым"
                )));
            }
        }
        let shares: f64 = Good::ALL.iter().map(|&good| self.goods.get(good).initial_share).sum();
        if (shares - 1.0).abs() > 1e-6 {
            return Err(ConfigError(format!("сумма goods.*.initial_share должна быть 1, сейчас {shares}")));
        }
        Ok(())
    }
}

/// Заодно отсекает NaN и бесконечности: они не входят ни в один промежуток.
fn check<T: Copy + PartialOrd + fmt::Display>(
    name: &str,
    value: T,
    min: T,
    max: T,
) -> Result<(), ConfigError> {
    if (min..=max).contains(&value) {
        Ok(())
    } else {
        Err(ConfigError(format!("{name} должно быть от {min} до {max}, сейчас {value}")))
    }
}
