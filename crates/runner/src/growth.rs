//! Развитие мастеров в одном мире: сколько приносит опыт и сколько всего сделано.

use economy_core::{DAYS_PER_YEAR, Good, Stats, World};

/// Меньше – и трети профессии не сравнить.
const MIN_WORKERS: usize = 3;

/// Копит разницу доходов опытных и неопытных по концам месяцев последнего года.
pub struct SkillDiary {
    from: u32,
    sum: f64,
    weight: f64,
}

impl SkillDiary {
    pub fn new(days: u32) -> Self {
        Self { from: days.saturating_sub(DAYS_PER_YEAR), sum: 0.0, weight: 0.0 }
    }

    /// Вызывается в конце каждого месяца.
    pub fn record(&mut self, world: &World) {
        if world.day() <= self.from {
            return;
        }
        for good in Good::ALL {
            let workers = world
                .bot_professions()
                .iter()
                .enumerate()
                .filter(|&(bot, &profession)| {
                    profession == good && !world.is_training(bot) && !world.is_jobless(bot)
                })
                .map(|(bot, _)| world.bot(bot))
                .map(|view| (view.skill, view.income))
                .collect::<Vec<_>>();
            if let Some(gap) = thirds_gap(workers.clone()) {
                self.sum += gap * workers.len() as f64;
                self.weight += workers.len() as f64;
            }
        }
    }

    /// Средняя по профессиям разница дневного дохода опытной и неопытной трети. Большие профессии весят больше.
    pub fn finish(&self) -> Option<f64> {
        (self.weight > 0.0).then_some(self.sum / self.weight)
    }
}

/// Средний доход самой опытной трети минус самой неопытной. В паре – опыт и доход.
fn thirds_gap(mut workers: Vec<(f64, f64)>) -> Option<f64> {
    // Без опыта сравнивать нечего: порядок ботов был бы случайным.
    if workers.len() < MIN_WORKERS || workers.iter().all(|&(skill, _)| skill == 0.0) {
        return None;
    }
    workers.sort_by(|a, b| a.0.total_cmp(&b.0));
    let third = workers.len() / 3;
    let income = |group: &[(f64, f64)]| group.iter().map(|&(_, income)| income).sum::<f64>() / third as f64;
    Some(income(&workers[workers.len() - third..]) - income(&workers[..third]))
}

/// Средние цены базового года. Для товара, которого в мире нет, – ноль.
pub fn base_prices(history: &[Stats], warmup: &[u32; Good::COUNT]) -> [f64; Good::COUNT] {
    Good::ALL.map(|good| {
        let start = warmup[good as usize];
        let prices: Vec<f64> = history
            .iter()
            .filter(|stats| stats.day > start && stats.day <= start + DAYS_PER_YEAR)
            .filter_map(|stats| stats.goods[good as usize].price)
            .collect();
        if prices.is_empty() { 0.0 } else { prices.iter().sum::<f64>() / prices.len() as f64 }
    })
}

/// Всё, что куплено для себя за последний год, вместе с билетами и работой мастеров, в постоянных ценах.
pub fn sales_value(history: &[Stats], prices: &[f64; Good::COUNT]) -> f64 {
    let last = history.last().map_or(0, |stats| stats.day);
    let year = history.iter().filter(|stats| stats.day + DAYS_PER_YEAR > last);
    year.flat_map(|stats| stats.goods.iter().zip(prices)).map(|(sold, price)| sold.sales * price).sum()
}

/// Всё, что сделано за последний год, в постоянных ценах. Билеты не считаем: пустые места – не товар.
/// У тех, кого нанимают, считаем только проданную работу: время без заказа ничего не дало.
pub fn output_value(history: &[Stats], prices: &[f64; Good::COUNT]) -> f64 {
    let last = history.last().map_or(0, |stats| stats.day);
    history
        .iter()
        .filter(|stats| stats.day + DAYS_PER_YEAR > last)
        .flat_map(|stats| {
            Good::ALL.map(|good| {
                let made = &stats.goods[good as usize];
                (good, if good.is_hired() { made.sales } else { made.output })
            })
        })
        .filter(|&(good, _)| good != Good::Shows && good != Good::Trade)
        .map(|(good, output)| output * prices[good as usize])
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thirds_are_picked_by_skill() {
        let workers =
            vec![(0.9, 100.0), (0.1, 10.0), (0.5, 1000.0), (0.8, 80.0), (0.2, 30.0), (0.4, 0.0), (0.45, 5.0)];
        assert_eq!(thirds_gap(workers), Some(90.0 - 20.0));
        assert_eq!(thirds_gap(vec![(0.1, 1.0), (0.2, 2.0)]), None, "мало работников");
        assert_eq!(thirds_gap(vec![(0.0, 1.0); 9]), None, "опыта в мире нет");
    }

    #[test]
    fn output_is_counted_in_base_year_prices() {
        let history: Vec<Stats> = (0..=36)
            .map(|month| {
                let mut stats = Stats { day: month * 30, ..Stats::default() };
                for good in &mut stats.goods {
                    good.price = Some(if (13..=24).contains(&month) { 10.0 } else { 999.0 });
                    good.output = f64::from(month > 24);
                }
                stats
            })
            .collect();
        let prices = base_prices(&history, &[DAYS_PER_YEAR; Good::COUNT]);
        assert_eq!(prices, [10.0; Good::COUNT]);
        // 12 месяцев по единице каждого из пяти товаров, без билетов и непроданного времени строителей и врачей.
        assert_eq!(output_value(&history, &prices), 600.0);
    }
}
