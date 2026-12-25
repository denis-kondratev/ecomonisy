use serde::Serialize;

use crate::Money;

/// Показатели мира на конец дня.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Stats {
    pub day: u32,
    pub money_supply: i128,
    pub money_gini: f64,
}

/// Индекс Джини для неотрицательных сумм: 0 – поровну, ближе к 1 – всё у одного.
pub fn gini(values: &[Money]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    let total: i128 = sorted.iter().map(|&v| i128::from(v)).sum();
    if total == 0 {
        return 0.0;
    }
    let n = sorted.len() as i128;
    let weighted: i128 =
        sorted.iter().enumerate().map(|(i, &v)| (2 * (i as i128 + 1) - n - 1) * i128::from(v)).sum();
    weighted as f64 / (n * total) as f64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gini_of_known_cases() {
        assert_eq!(gini(&[]), 0.0);
        assert_eq!(gini(&[0, 0]), 0.0);
        assert_eq!(gini(&[5, 5, 5, 5]), 0.0);
        assert_eq!(gini(&[0, 8, 0, 0]), 0.75);
    }
}
