//! Случайность без хранимого состояния.
//!
//! Число зависит только от (seed, день, субъект, назначение, номер броска).
//! Поэтому лишний бросок в одной ветке «Развилки» не сдвигает остальные.

use crate::math;

/// Зачем нужен бросок. Числа менять нельзя: от них зависят все прогоны.
#[derive(Clone, Copy, Debug)]
#[repr(u64)]
pub enum Purpose {
    InitialMoney = 1,
    Profession = 2,
    Talent = 3,
    MarketOrder = 4,
    Offers = 5,
    PriceSpeed = 6,
    Resolve = 7,
    CareerDay = 8,
    CareerChange = 9,
    Ambition = 10,
    PriceDay = 11,
    Rivals = 12,
    ShowOffers = 13,
    PhoneOffers = 14,
    PhoneLife = 15,
    Envy = 16,
    Neighbours = 17,
    FarFriends = 18,
    Novelty = 19,
    News = 20,
    WorkTrial = 21,
    Fans = 22,
    HousingOffers = 23,
    FurnitureOffers = 24,
    Illness = 25,
    MedicineOffers = 26,
    LessonOffers = 27,
    Frugality = 28,
    Ceiling = 29,
    Land = 30,
    TradeRoutes = 31,
    ClothesOffers = 32,
    Risk = 33,
    Vacancies = 34,
    FirmOpening = 35,
}

#[derive(Clone, Debug)]
pub struct Rng {
    key: u64,
    draws: u64,
}

impl Rng {
    pub fn new(seed: u64, day: u32, subject: u32, purpose: Purpose) -> Self {
        let mut key = mix(seed);
        for part in [u64::from(day), u64::from(subject), purpose as u64] {
            key = mix(key ^ part);
        }
        Self { key, draws: 0 }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.draws += 1;
        mix(self.key.wrapping_add(self.draws.wrapping_mul(GOLDEN)))
    }

    /// Равномерно в [0, 1).
    pub fn uniform(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Равномерно от 0 до `limit - 1`.
    pub fn below(&mut self, limit: usize) -> usize {
        self.below_u64(limit as u64) as usize
    }

    /// То же для чисел, которые в браузере не помещаются в `usize`.
    pub fn below_u64(&mut self, limit: u64) -> u64 {
        // Старшая половина произведения вместо остатка: без перекоса и без деления.
        ((u128::from(self.next_u64()) * u128::from(limit)) >> 64) as u64
    }

    /// Стандартное нормальное распределение (Бокс – Мюллер).
    pub fn normal(&mut self) -> f64 {
        let radius = (-2.0 * math::ln(1.0 - self.uniform())).sqrt();
        radius * math::cos(std::f64::consts::TAU * self.uniform())
    }
}

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// Перемешивание из SplitMix64.
fn mix(value: u64) -> u64 {
    let mut z = value.wrapping_add(GOLDEN);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extra_draws_do_not_affect_other_subjects() {
        let expected = Rng::new(7, 3, 2, Purpose::InitialMoney).next_u64();
        let mut other = Rng::new(7, 3, 1, Purpose::InitialMoney);
        for _ in 0..100 {
            other.next_u64();
        }
        let actual = Rng::new(7, 3, 2, Purpose::InitialMoney).next_u64();
        assert_eq!(expected, actual);
        assert_ne!(expected, other.next_u64());
    }

    #[test]
    fn distributions_look_right() {
        let n = 100_000;
        let mut rng = Rng::new(1, 0, 0, Purpose::InitialMoney);
        let mean = (0..n).map(|_| rng.uniform()).sum::<f64>() / f64::from(n);
        assert!((mean - 0.5).abs() < 0.01, "среднее {mean}");

        let mut counts = [0i32; 3];
        (0..n).for_each(|_| counts[rng.below(3)] += 1);
        assert!(counts.iter().all(|&count| (count - n / 3).abs() < 1000), "{counts:?}");

        let draws: Vec<f64> = (0..n).map(|_| rng.normal()).collect();
        let mean = draws.iter().sum::<f64>() / f64::from(n);
        let variance = draws.iter().map(|x| (x - mean) * (x - mean)).sum::<f64>() / f64::from(n);
        assert!(mean.abs() < 0.02, "среднее {mean}");
        assert!((variance - 1.0).abs() < 0.03, "дисперсия {variance}");
    }
}
