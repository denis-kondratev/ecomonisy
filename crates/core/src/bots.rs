use serde::{Deserialize, Serialize};

use crate::budget::Savings;
use crate::firms::{Estate, Firm};
use crate::goods::Qty;
use crate::level::{LOWEST_CEILING, TOP_LEVEL};
use crate::needs::Need;
use crate::rng::{Purpose, Rng};
use crate::search::PriceSearch;
use crate::social::acquaint;
use crate::traders::Cart;
use crate::villages::homes;
use crate::work_trial::WorkTrial;
use crate::{AccountId, DAYS_PER_MONTH, DAYS_PER_YEAR, Good, Money, WorldConfig};

/// Данные ботов лежат в отдельных массивах, индекс – номер бота.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub(crate) struct Bots {
    pub accounts: Vec<AccountId>,
    pub profession: Vec<Good>,
    /// Талант в каждой профессии: `talent[профессия][бот]`.
    pub talent: [Vec<f64>; Good::COUNT],
    /// Удовлетворённость от 0 до 1: `satisfaction[потребность][бот]`.
    pub satisfaction: [Vec<f64>; Need::COUNT],
    /// Доля рабочего дня, отработанная сегодня.
    pub labor: Vec<f64>,
    /// Цена единицы, по которой бот продаёт товар: `price[товар][бот]`.
    pub price: [Vec<f64>; Good::COUNT],
    /// Продал ли бот сегодня хоть немного: `sold_today[товар][бот]`.
    pub sold_today: [Vec<bool>; Good::COUNT],
    /// Сколько дней подряд товар лежит без единой продажи: `unsold_days[товар][бот]`.
    pub unsold_days: [Vec<u32>; Good::COUNT],
    /// Насколько быстро бот меняет цену по старому правилу.
    pub price_speed: Vec<f64>,
    /// Сдвиг, из-за которого продавцы пересматривают цены в разные дни.
    pub price_day: Vec<u32>,
    pub price_search: Vec<PriceSearch>,
    /// Выручка и свой товар, взятый себе, минус износ инструментов.
    pub income_today: Vec<f64>,
    /// Средний дневной доход за последнее время.
    pub income: Vec<f64>,
    /// Сколько дней бот работает в нынешней профессии.
    pub work_days: Vec<u32>,
    /// Решимость от 0 до 1: насколько охотно бот меняет профессию.
    pub resolve: Vec<f64>,
    /// Амбициозность от 0 до 1: как быстро и до какого предела растёт желаемый доход.
    pub ambition: Vec<f64>,
    /// Завистливость от 0 до 1: насколько бот хочет не отстать от знакомых.
    pub envy: Vec<f64>,
    /// Бережливость от 0 до 1: насколько бот сдерживает желания, пока не накопил запас.
    pub frugality: Vec<f64>,
    /// Сколько бот обычно тратит за день на необходимое.
    pub essential_spending: Vec<f64>,
    /// Насколько сегодня хочется каждой потребности, от 0 до 1: `desire[потребность][бот]`.
    pub desire: [Vec<f64>; Need::COUNT],
    /// Личный потолок: до какой по счёту потребности боту всё это нужно.
    pub ceiling: Vec<f64>,
    /// Уровень жизни вчера вечером и желаемый уровень на сегодня.
    pub level: Vec<f64>,
    pub desired_level: Vec<f64>,
    /// Знакомые каждого бота. Связи взаимные и постоянные.
    pub friends: Vec<Vec<u32>>,
    /// Готов ли бот к телефону. Однажды решившись, он больше не сомневается.
    pub phone_ready: Vec<bool>,
    /// Знает ли бот, что телефоны бывают.
    pub phone_known: Vec<bool>,
    /// Желаемый доход в день, в стоимостях дневной еды.
    pub goal: Vec<f64>,
    /// День месяца, когда бот пересматривает цель накоплений и профессию.
    pub review_day: Vec<u32>,
    /// Опыт от 0 до 1 в каждой профессии: `skill[профессия][бот]`.
    pub skill: [Vec<f64>; Good::COUNT],
    /// Сколько ботов могут найти продавца.
    pub reach: Vec<f64>,
    /// Собирает ли бот инструменты на следующую машину.
    pub machine_goal: Vec<bool>,
    /// Сколько своего товара бот сегодня сделал.
    pub made_today: Vec<Qty>,
    /// Сколько своего товара сегодня купили, вместе со взятым себе.
    pub taken_today: Vec<Qty>,
    /// То же в среднем за день, в единицах, за тот же срок, что и доход.
    pub sales: Vec<f64>,
    /// То же за `firms.steady_days`: по этим продажам нанимают.
    pub steady_sales: Vec<f64>,
    /// Сколько бот мог бы делать в среднем за день, работая в полную силу.
    pub capacity: Vec<f64>,
    /// Сколько дней осталось учиться новой профессии.
    pub training_left: Vec<u32>,
    pub career_changes: Vec<u32>,
    /// Сколько дней ещё прослужит телефон, 0 – работающего телефона нет.
    pub phone_left: Vec<u32>,
    /// Сделанная часть телефона, которая меньше тысячной доли.
    pub phone_rest: Vec<f64>,
    /// Качество телефона, каким его видят знакомые: по вчерашнему вечеру.
    pub phone_quality: Vec<f64>,
    /// Сегодня куплен новый телефон на смену целому.
    pub phone_replaced: Vec<bool>,
    /// Какого качества вещи бот делает сейчас.
    pub quality: Vec<f64>,
    /// Раз в сколько дней выступает артист.
    pub show_every: Vec<u32>,
    /// Сколько дней он уже готовит следующее выступление и сколько за них сделано в полных рабочих днях.
    pub rehearsal_days: Vec<u32>,
    pub rehearsed: Vec<f64>,
    /// Радость сверх полной от хорошего концерта: сначала проходит она.
    pub afterglow: Vec<f64>,
    /// Износ дома и мебели, который меньше тысячной доли единицы и ещё не списан.
    pub home_rest: Vec<f64>,
    pub furniture_rest: Vec<f64>,
    /// Тяжесть болезни от 0 до 1. Сколько её сегодня снял врач и сколько прошло само.
    pub illness: Vec<f64>,
    pub cured_today: Vec<f64>,
    pub rested_today: Vec<f64>,
    /// Проба качества или частоты выступлений.
    pub work_trial: Vec<WorkTrial>,
    /// Копилка на вещь для себя.
    pub need_savings: Vec<Savings>,
    /// Копилка на инструменты.
    pub tool_savings: Vec<Savings>,
    /// Село, где стоит дом, и село, где бот сейчас.
    pub home_village: Vec<u8>,
    pub village: Vec<u8>,
    /// Сколько дня отнимет дорога, в которой бот уже побывал.
    pub road_owed: Vec<f64>,
    pub cart: Vec<Cart>,
    /// Склонность к риску от 0 до 1: охотно ли бот открывает фирму и какую долю денег готов в неё вложить.
    pub risk: Vec<f64>,
    /// У кого бот работает. `None` – у него своё дело или работы нет.
    pub employer: Vec<Option<u32>>,
    /// Уволенный без дела. `profession` у него – прежняя.
    pub jobless: Vec<bool>,
    /// Сколько дней он ищет работу и какую дневную зарплату хочет.
    pub jobless_days: Vec<u32>,
    pub wished_wage: Vec<f64>,
    /// Ставка работника за единицу силы и сколько ему сейчас должны.
    pub wage: Vec<f64>,
    pub wage_due: Vec<Money>,
    /// Сколько машин фирма собиралась поставить на место работника, когда нанимала.
    pub promised_machines: Vec<u32>,
    /// Фирма, которой бот владеет, и имущество разорившейся, пока долги не погашены.
    pub firm: Vec<Option<Firm>>,
    pub estate: Vec<Option<Estate>>,
    /// Счёт фирмы каждого бота. Без фирм в мире – пусто.
    pub firm_account: Vec<AccountId>,
    /// С какого дня бот снова может открыть фирму.
    pub no_firm_until: Vec<u32>,
}

impl Bots {
    pub fn new(config: &WorldConfig, accounts: Vec<AccountId>, firm_account: Vec<AccountId>) -> Self {
        let seed = u64::from(config.seed);
        let count = accounts.len();
        let mut bots = Self {
            profession: Vec::with_capacity(count),
            talent: std::array::from_fn(|_| Vec::with_capacity(count)),
            satisfaction: Need::ALL.map(|need| {
                let start = match need {
                    Need::Housing => config.initial_goods.housing / config.housing.usual_size,
                    Need::Health => 1.0,
                    _ => config.needs.initial,
                };
                vec![start.min(1.0); count]
            }),
            labor: vec![0.0; count],
            price: Good::ALL.map(|good| vec![config.goods.get(good).initial_price; count]),
            sold_today: std::array::from_fn(|_| vec![false; count]),
            unsold_days: std::array::from_fn(|_| vec![0; count]),
            price_speed: Vec::with_capacity(count),
            price_day: Vec::with_capacity(count),
            price_search: vec![PriceSearch::default(); count],
            income_today: vec![0.0; count],
            income: vec![0.0; count],
            work_days: vec![0; count],
            resolve: Vec::with_capacity(count),
            ambition: Vec::with_capacity(count),
            envy: Vec::with_capacity(count),
            frugality: Vec::with_capacity(count),
            essential_spending: vec![0.0; count],
            desire: std::array::from_fn(|_| vec![1.0; count]),
            ceiling: Vec::with_capacity(count),
            level: vec![0.0; count],
            desired_level: vec![TOP_LEVEL; count],
            friends: acquaint(config),
            phone_ready: vec![false; count],
            phone_known: vec![false; count],
            goal: vec![config.ambition.modest_goal; count],
            review_day: Vec::with_capacity(count),
            skill: std::array::from_fn(|_| vec![0.0; count]),
            reach: vec![config.reach.start; count],
            machine_goal: vec![false; count],
            made_today: vec![0; count],
            taken_today: vec![0; count],
            sales: vec![0.0; count],
            steady_sales: vec![0.0; count],
            capacity: vec![0.0; count],
            training_left: vec![0; count],
            career_changes: vec![0; count],
            phone_left: vec![0; count],
            phone_rest: vec![0.0; count],
            phone_quality: vec![1.0; count],
            phone_replaced: vec![false; count],
            quality: vec![1.0; count],
            show_every: vec![1; count],
            rehearsal_days: vec![0; count],
            rehearsed: vec![0.0; count],
            afterglow: vec![0.0; count],
            home_rest: vec![0.0; count],
            furniture_rest: vec![0.0; count],
            illness: vec![0.0; count],
            cured_today: vec![0.0; count],
            rested_today: vec![0.0; count],
            work_trial: vec![WorkTrial::default(); count],
            need_savings: vec![Savings::default(); count],
            tool_savings: vec![Savings::default(); count],
            village: homes(config),
            home_village: homes(config),
            road_owed: vec![0.0; count],
            cart: vec![Cart::default(); count],
            risk: Vec::with_capacity(count),
            employer: vec![None; count],
            jobless: vec![false; count],
            jobless_days: vec![0; count],
            wished_wage: vec![0.0; count],
            wage: vec![0.0; count],
            wage_due: vec![0; count],
            promised_machines: vec![0; count],
            firm: vec![None; count],
            estate: vec![None; count],
            firm_account,
            no_firm_until: vec![0; count],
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

            let draw = Rng::new(seed, 0, bot, Purpose::PriceSpeed).uniform();
            let stock = &config.pricing.stock;
            bots.price_speed.push(stock.min_speed + draw * (stock.max_speed - stock.min_speed));
            let day = Rng::new(seed, 0, bot, Purpose::PriceDay).below(DAYS_PER_YEAR as usize);
            bots.price_day.push(day as u32);

            bots.resolve.push(Rng::new(seed, 0, bot, Purpose::Resolve).uniform());
            let shift = Rng::new(seed, 0, bot, Purpose::Ambition).normal() * config.ambition.deviation;
            bots.ambition.push((config.ambition.mean + shift).clamp(0.0, 1.0));
            bots.envy.push(Rng::new(seed, 0, bot, Purpose::Envy).uniform());
            let shift = Rng::new(seed, 0, bot, Purpose::Frugality).normal() * config.reserve.deviation;
            bots.frugality.push((config.reserve.frugality + shift).clamp(0.0, 1.0));
            let shift = Rng::new(seed, 0, bot, Purpose::Ceiling).normal() * config.ceiling.deviation;
            bots.ceiling.push((config.ceiling.mean + shift).clamp(LOWEST_CEILING, TOP_LEVEL));
            let shift = Rng::new(seed, 0, bot, Purpose::Risk).normal() * config.firms.deviation;
            bots.risk.push((config.firms.risk + shift).clamp(0.0, 1.0));
            let day = Rng::new(seed, 0, bot, Purpose::CareerDay).below(DAYS_PER_MONTH as usize);
            bots.review_day.push(day as u32);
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
