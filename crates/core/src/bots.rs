use serde::{Deserialize, Serialize};

use crate::needs::NEEDS;
use crate::rng::{Purpose, Rng};
use crate::{AccountId, Good, WorldConfig};

/// Данные ботов лежат в отдельных массивах, индекс – номер бота.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Bots {
    pub accounts: Vec<AccountId>,
    pub profession: Vec<Good>,
    /// Талант в каждой профессии: `talent[профессия][бот]`.
    pub talent: [Vec<f64>; Good::COUNT],
    /// Удовлетворённость едой и одеждой: `satisfaction[товар][бот]`.
    pub satisfaction: [Vec<f64>; NEEDS.len()],
    /// Доля рабочего дня, отработанная сегодня.
    pub labor: Vec<f64>,
    /// Цена единицы, по которой бот продаёт товар: `price[товар][бот]`.
    pub price: [Vec<f64>; Good::COUNT],
}

impl Bots {
    pub fn new(config: &WorldConfig, accounts: Vec<AccountId>) -> Self {
        let seed = u64::from(config.seed);
        let count = accounts.len();
        let mut bots = Self {
            profession: Vec::with_capacity(count),
            talent: std::array::from_fn(|_| Vec::with_capacity(count)),
            satisfaction: std::array::from_fn(|_| vec![config.needs.initial; count]),
            labor: vec![0.0; count],
            price: Good::ALL.map(|good| vec![config.goods.get(good).initial_price; count]),
            accounts,
        };
        for bot in 0..config.population {
            let draw = Rng::new(seed, 0, bot, Purpose::Profession).uniform();
            bots.profession.push(pick_profession(config, draw));

            let mut talent = Rng::new(seed, 0, bot, Purpose::Talent);
            for values in &mut bots.talent {
                let value = config.talent.mean + talent.normal() * config.talent.deviation;
                values.push(value.max(config.talent.min));
            }
        }
        bots
    }

    pub fn len(&self) -> usize {
        self.accounts.len()
    }
}

fn pick_profession(config: &WorldConfig, draw: f64) -> Good {
    let mut left = draw;
    for good in Good::ALL {
        left -= config.goods.get(good).initial_share;
        if left < 0.0 {
            return good;
        }
    }
    // Сумма долей из-за округления может быть чуть меньше единицы.
    Good::Food
}
