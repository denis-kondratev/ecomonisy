//! Уроки и учитель (раздел 4 описания, «Уроки»).

use crate::choice::Shopper;
use crate::goods::{UNIT, to_units};
use crate::needs::Need;
use crate::{Good, SimError, World};

impl World {
    /// Какую долю недостающего опыта даёт урок.
    fn lesson_step(&self) -> f64 {
        self.config.lessons.work_days / self.config.skill.learning_days
    }

    /// Во сколько бот ценит урок: сколько он добавит к доходу за срок окупаемости и насколько хочется развиваться.
    pub(crate) fn lesson_worth(&self, shopper: &Shopper) -> f64 {
        let bot = shopper.bot;
        let interest =
            self.config.lessons.worth * self.money(bot) as f64 * self.priority(Need::Development, bot);
        self.lesson_income(bot) * self.config.lessons.payback_days + interest
    }

    /// Сколько урок прибавит к дневному доходу. Как и с машиной, считаем по продажам: кто и сейчас не распродаёт
    /// товар, тому прибавка к выпуску ничего не даст. Артисту опыт помогает только расти в известности, это
    /// в деньгах он не считает.
    fn lesson_income(&self, bot: usize) -> f64 {
        let profession = self.bots.profession[bot];
        if !profession.uses_tools() || self.is_jobless(bot) {
            return 0.0;
        }
        // Работнику платят за силу, а распродан ли товар – забота фирмы.
        let is_hired = self.employer(bot).is_some();
        if !is_hired && !self.sells_out(bot) {
            return 0.0;
        }
        let gained = (1.0 - self.bots.skill[profession as usize][bot]) * self.lesson_step();
        let extra = (self.config.skill.top_skill - 1.0) * gained / self.skill_factor(profession, bot);
        if is_hired { self.bots.income[bot].max(0.0) * extra } else { self.daily_revenue(bot, extra) }
    }

    /// Вечер после урока: опыта в своём деле больше, а интерес на время удовлетворён.
    pub(crate) fn learn(&mut self) -> Result<(), SimError> {
        if !self.is_available(Good::Lessons) {
            return Ok(());
        }
        let step = self.lesson_step();
        for bot in 0..self.bots.len() {
            let taken = self.goods.own(Good::Lessons, bot);
            if taken == 0 {
                continue;
            }
            self.goods.consume(Good::Lessons, bot, taken)?;
            let skill = &mut self.bots.skill[self.bots.profession[bot] as usize][bot];
            *skill += (1.0 - *skill) * step * to_units(taken);
        }
        Ok(())
    }

    /// Сколько ещё можно учиться сегодня: в день помещается один урок.
    pub(crate) fn lesson_left(&self, bot: usize) -> f64 {
        to_units((UNIT - self.goods.own(Good::Lessons, bot)).max(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;
    use crate::goods::{Goods, Qty, basics};
    use crate::rng::Purpose;
    use crate::{DAYS_PER_YEAR, Money};

    const PRICE: f64 = 800.0;
    const PUPIL: usize = 0;
    const TEACHER: usize = 1;

    /// Сытый фермер, который всё распродаёт, и учитель со свободным временем. Остальные потребности закрыты.
    fn school(money: Money, skill: f64) -> World {
        let mut config = default_config();
        config.population = 2;
        (config.initial_money.mean, config.initial_money.deviation) = (money, 0);
        let mut world = World::new(config).unwrap();
        world.goods = Goods::new(2, basics(3 * UNIT, 100 * UNIT, 0));
        world.bots.profession = vec![Good::Food, Good::Lessons];
        for satisfaction in &mut world.bots.satisfaction {
            satisfaction.fill(1.0);
        }
        world.bots.review_day.fill(29);
        world.bots.skill[Good::Food as usize][PUPIL] = skill;
        (world.bots.sales[PUPIL], world.bots.capacity[PUPIL]) = (3.0, 3.0);
        world.bots.price[Good::Food as usize][PUPIL] = 250.0;
        world.bots.price[Good::Lessons as usize].fill(PRICE);
        world.market_price[Good::Lessons as usize] = PRICE;
        world
    }

    /// День у учителя. Возвращает, сколько его времени купил ученик.
    fn lesson(world: &mut World) -> Qty {
        world.goods.produce(Good::Lessons, TEACHER, 10 * UNIT).unwrap();
        let mut fair = world.open_fair();
        let mut rng = world.rng(PUPIL, Purpose::Offers);
        world.go_shopping(PUPIL, &mut fair, &mut rng).unwrap();
        let taken = world.goods.own(Good::Lessons, PUPIL);
        world.consume().unwrap();
        world.close_services().unwrap();
        world.learn().unwrap();
        world.goods.verify().unwrap();
        world.ledger.verify().unwrap();
        taken
    }

    /// Урок даёт столько же опыта, сколько пять дней работы, и больше одного в день не взять.
    #[test]
    fn lesson_is_worth_five_days_of_work() {
        let mut world = school(10_000_000, 0.0);
        assert_eq!(lesson(&mut world), UNIT, "денег хватило бы и на десять уроков");
        let after_lesson = world.bots.skill[Good::Food as usize][PUPIL];
        let work = |days: u32| {
            let mut world = school(0, 0.0);
            world.bots.labor[PUPIL] = 1.0;
            (0..days).for_each(|_| world.practise());
            world.bots.skill[Good::Food as usize][PUPIL]
        };
        assert!((after_lesson / work(5) - 1.0).abs() < 0.01, "{after_lesson} и {}", work(5));
    }

    /// Новичок учится, чтобы больше зарабатывать, мастер – изредка, ради интереса.
    #[test]
    fn master_takes_lessons_less_often_than_a_novice() {
        let taken = |skill: f64, interest: bool| {
            let mut world = school(1_000_000, skill);
            world.config.lessons.worth = if interest { world.config.lessons.worth } else { 0.0 };
            let mut sum = 0;
            for day in 1..=DAYS_PER_YEAR {
                world.day = day;
                sum += lesson(&mut world);
                // Опыт не меняется, чтобы сравнить именно новичка и мастера.
                world.bots.skill[Good::Food as usize][PUPIL] = skill;
                world.bots.satisfaction[Need::Food as usize][PUPIL] = 1.0;
                world.bots.satisfaction[Need::Clothes as usize][PUPIL] = 1.0;
                let spent = 1_000_000 - world.money(PUPIL);
                world
                    .ledger
                    .transfer(world.bots.accounts[TEACHER], world.bots.accounts[PUPIL], spent)
                    .unwrap();
            }
            to_units(sum)
        };
        let (novice, master) = (taken(0.0, true), taken(1.0, true));
        assert!(novice > 5.0 * master && master > 5.0, "новичок {novice}, мастер {master}");
        // Мастеру деньгами урок ничего не прибавит.
        assert_eq!(taken(1.0, false), 0.0);
        assert!(taken(0.0, false) > 0.0);
    }

    /// Кто не распродаёт сделанное, тому незачем делать больше.
    #[test]
    fn bot_without_buyers_does_not_study_for_income() {
        let mut world = school(1_000_000, 0.0);
        world.config.lessons.worth = 0.0;
        world.bots.sales[PUPIL] = 1.0;
        assert_eq!(lesson(&mut world), 0);
        world.bots.sales[PUPIL] = 3.0;
        assert_eq!(lesson(&mut world), UNIT);
    }

    #[test]
    fn teacher_does_not_teach_himself() {
        let mut world = school(10_000_000, 0.0);
        world.bots.profession = vec![Good::Lessons, Good::Food];
        world.goods.produce(Good::Lessons, PUPIL, 10 * UNIT).unwrap();
        let mut fair = world.open_fair();
        let mut rng = world.rng(PUPIL, Purpose::Offers);
        world.go_shopping(PUPIL, &mut fair, &mut rng).unwrap();
        assert_eq!(world.goods.own(Good::Lessons, PUPIL), 0);
    }
}
