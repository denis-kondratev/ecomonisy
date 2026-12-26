//! Болезнь и врач (раздел 4 описания, «Болезнь»).

use crate::choice::Shopper;
use crate::goods::to_units;
use crate::needs::Need;
use crate::rng::Purpose;
use crate::{DAYS_PER_YEAR, Good, SimError, World};

/// Меньшая тяжесть – ошибка округления, бот уже здоров.
const CURED: f64 = 1e-9;

impl World {
    /// Утро: здоровый может заболеть. Шанс у всех один и от мира вокруг не зависит.
    pub(crate) fn fall_ill(&mut self) {
        if !self.is_available(Good::Medicine) {
            return;
        }
        let chance = self.config.medicine.illnesses_per_year / f64::from(DAYS_PER_YEAR);
        for bot in 0..self.bots.len() {
            if self.bots.illness[bot] == 0.0 && self.rng(bot, Purpose::Illness).uniform() < chance {
                self.bots.illness[bot] = 1.0;
            }
        }
    }

    /// Какую часть выпуска оставляет болезнь.
    pub(crate) fn fitness(&self, bot: usize) -> f64 {
        1.0 - self.config.medicine.lost_output * self.bots.illness[bot]
    }

    /// Сколько тяжести останется к утру, если больше не лечиться: немного проходит само, а остальное снимает врач,
    /// чьё время бот уже купил сегодня.
    fn illness_tomorrow(&self, bot: usize) -> f64 {
        let config = &self.config.medicine;
        let cured = config.cured_per_day * to_units(self.goods.own(Good::Medicine, bot));
        (self.bots.illness[bot] - 1.0 / config.illness_days - cured).max(0.0)
    }

    /// Во сколько бот ценит день врача, пока болезнь тяжела настолько: доход, который он иначе потеряет, и само
    /// здоровье. Без врача болезнь с тяжестью `s` отнимет ещё `lost_output * illness_days * s² / 2` рабочих дней,
    /// отсюда и первое слагаемое: обе части растут вместе с тяжестью.
    pub(crate) fn medicine_worth(&self, shopper: &Shopper) -> f64 {
        let (config, bot) = (&self.config.medicine, shopper.bot);
        let saved_days = config.cured_per_day * config.lost_output * config.illness_days;
        let income = saved_days * self.bots.income[bot].max(0.0);
        let health = config.worth * self.money(bot) as f64 * self.taste(Need::Health, bot);
        (income + health) * self.illness_tomorrow(bot)
    }

    /// Сколько дней врача стоит взять, если первый из них бот ценит в `worth`. Лечатся, пока следующая доля
    /// ещё стоит своей цены: ценность падает вместе с тяжестью.
    pub(crate) fn medicine_worth_taking(&self, bot: usize, worth: f64, price: f64) -> f64 {
        self.illness_tomorrow(bot) / self.config.medicine.cured_per_day * (1.0 - price / worth)
    }

    /// Вечер: часть болезни проходит сама, остальное снимает врач.
    pub(crate) fn recover(&mut self) -> Result<(), SimError> {
        if !self.is_available(Good::Medicine) {
            return Ok(());
        }
        for bot in 0..self.bots.len() {
            let ill = self.bots.illness[bot];
            let left = self.illness_tomorrow(bot);
            let rested = ill.min(1.0 / self.config.medicine.illness_days);
            let bought = self.goods.own(Good::Medicine, bot);
            self.goods.consume(Good::Medicine, bot, bought)?;
            let left = if left < CURED { 0.0 } else { left };
            self.bots.rested_today[bot] = rested;
            self.bots.cured_today[bot] = ill - rested - left;
            self.bots.illness[bot] = left;
            self.bots.satisfaction[Need::Health as usize][bot] = 1.0 - left;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::{Goods, Qty, UNIT, basics};
    use crate::{Money, WorldConfig};

    const PRICE: f64 = 800.0;
    const DOCTOR: usize = 0;

    /// Врач, у которого вдоволь времени, и сытые пациенты с одинаковыми деньгами и доходом.
    fn clinic(patients: usize, money: Money, income: f64) -> World {
        let mut config: WorldConfig = default_config();
        config.population = patients as u32 + 1;
        (config.initial_money.mean, config.initial_money.deviation) = (money, 0);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(patients + 1, basics(3 * UNIT, 100 * UNIT, 0));
        world.bots.profession.fill(Good::Food);
        world.bots.profession[DOCTOR] = Good::Medicine;
        world.bots.satisfaction[Need::Food as usize].fill(1.0);
        world.bots.review_day.fill(29);
        world.bots.income.fill(income);
        world.bots.price[Good::Medicine as usize].fill(PRICE);
        world.market_price[Good::Medicine as usize] = PRICE;
        world
    }

    /// Приём у врача. Возвращает, сколько его времени купили.
    fn reception(world: &mut World) -> Qty {
        world.goods.produce(Good::Medicine, DOCTOR, 1_000_000 * UNIT).unwrap();
        let mut fair = world.open_fair();
        let before = world.goods.shop(Good::Medicine, DOCTOR);
        for bot in 1..world.bots.len() {
            let mut rng = world.rng(bot, Purpose::Offers);
            world.go_shopping(bot, &mut fair, &mut rng).unwrap();
        }
        let sold = before - world.goods.shop(Good::Medicine, DOCTOR);
        world.close_services().unwrap();
        world.recover().unwrap();
        world.goods.verify().unwrap();
        world.ledger.verify().unwrap();
        sold
    }

    /// Простой мир с расчётным ответом: врачей нужно столько, сколько дней работы купят за год все больные.
    /// Лечатся в первый же день, до тяжести, при которой следующий день врача уже не стоит своей цены.
    #[test]
    fn as_many_doctors_are_needed_as_calculated() {
        let (patients, money, income, years) = (300, 1_000_000, 500.0, 20);
        let mut world = clinic(patients, money, income);
        let config = world.config.medicine.clone();
        let mut sold = 0;
        for _ in 0..years * DAYS_PER_YEAR {
            world.day += 1;
            world.fall_ill();
            sold += reception(&mut world);
            for bot in 1..=patients {
                // Потраченное возвращаем: денег у пациентов всегда поровну.
                let spent = money - world.money(bot);
                world.ledger.transfer(world.bots.accounts[DOCTOR], world.bots.accounts[bot], spent).unwrap();
            }
        }
        let saved_days = config.cured_per_day * config.lost_output * config.illness_days;
        let full_worth = saved_days * income + config.worth * money as f64;
        let (daily_rest, threshold) = (1.0 / config.illness_days, PRICE / full_worth);
        let visits = (1.0 - daily_rest - threshold) / config.cured_per_day;
        // Заболеть может только здоровый: к среднему ожиданию добавляются дни самой болезни.
        let sick_days = 1.0 + threshold / daily_rest;
        let wait = f64::from(DAYS_PER_YEAR) / config.illnesses_per_year + sick_days;
        let expected = patients as f64 * visits / wait;
        let doctors = to_units(sold) / f64::from(years * DAYS_PER_YEAR);
        assert!((doctors / expected - 1.0).abs() < 0.03, "{doctors} врачей вместо {expected}");
    }

    #[test]
    fn untreated_illness_passes_in_a_month_and_halves_output() {
        let mut world = clinic(1, 0, 0.0);
        let healthy = world.health(1);
        world.bots.illness[1] = 1.0;
        assert_eq!(world.health(1), healthy / 2.0);
        for day in 1..=30 {
            assert!(world.bots.illness[1] > 0.0, "день {day}");
            assert_eq!(reception(&mut world), 0, "без денег не лечат");
            let left = 1.0 - f64::from(day) / 30.0;
            assert!((world.bots.satisfaction[Need::Health as usize][1] - (1.0 - left)).abs() < 1e-9);
        }
        assert_eq!((world.bots.illness[1], world.health(1)), (0.0, healthy));
    }

    /// Каждая из двух причин лечиться действует и сама по себе, а голодному не до врача.
    #[test]
    fn doctor_is_hired_for_income_or_for_health_itself() {
        let bought = |income: f64, worth: f64, food: f64| {
            let mut world = clinic(1, 1_000_000, income);
            world.config.medicine.worth = worth;
            world.bots.illness[1] = 1.0;
            world.bots.satisfaction[Need::Food as usize][1] = food;
            reception(&mut world)
        };
        assert_eq!(bought(0.0, 0.0, 1.0), 0);
        assert!(bought(1000.0, 0.0, 1.0) > UNIT);
        assert!(bought(0.0, 0.016, 1.0) > UNIT);
        assert_eq!(bought(1000.0, 0.016, 0.0), 0);
    }

    /// Кому и когда болеть, не зависит ни от денег, ни от еды, ни от того, лечатся ли остальные.
    #[test]
    fn illness_does_not_look_at_the_world() {
        let first_days = |money: Money| {
            let mut world = clinic(200, money, 0.0);
            let mut days = vec![0; 201];
            for day in 1..=DAYS_PER_YEAR {
                world.day = day;
                world.fall_ill();
                let ill = world.bots.illness.iter().zip(&mut days);
                ill.filter(|(ill, first)| **ill > 0.0 && **first == 0).for_each(|(_, first)| *first = day);
            }
            days
        };
        let days = first_days(0);
        assert_eq!(days, first_days(1_000_000));
        let share = days.iter().filter(|&&day| day > 0).count() as f64 / days.len() as f64;
        // Не заболеют за год `exp(-2)` ботов.
        assert!((share - 0.865).abs() < 0.07, "{share}");
    }

    #[test]
    fn nobody_falls_ill_without_the_rule() {
        let mut config = default_config();
        config.switches.medicine = false;
        let mut world = World::new(config).unwrap();
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
        }
        assert!(world.bots.illness.iter().all(|&ill| ill == 0.0));
        assert_eq!(world.workers()[Good::Medicine as usize], 0);
    }
}
