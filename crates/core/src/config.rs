use std::fmt;

use serde::{Deserialize, Serialize};

use crate::level::{LOWEST_CEILING, TOP_LEVEL};
use crate::needs::Need;
use crate::{Good, Money};

/// Параметры мира. Опечатка в имени поля – ошибка, а не тихое значение по умолчанию.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorldConfig {
    pub seed: u32,
    pub population: u32,
    pub switches: Switches,
    pub initial_money: InitialMoney,
    pub initial_goods: InitialGoods,
    pub talent: Talent,
    pub ambition: Ambition,
    pub goods: PerGood<GoodConfig>,
    pub production: Production,
    pub consumption: Consumption,
    pub social: Social,
    pub needs: Needs,
    pub phones: Phones,
    pub market: Market,
    pub pricing: Pricing,
    pub career: Career,
    pub skill: Skill,
    pub machines: Machines,
    pub reach: Reach,
    pub quality: Quality,
    pub concerts: Concerts,
    pub housing: Housing,
    pub furniture: Furniture,
    pub medicine: Medicine,
    pub lessons: Lessons,
    pub reserve: Reserve,
    pub ceiling: Ceiling,
    pub villages: Villages,
    pub land: Land,
    pub traders: Traders,
    pub firms: Firms,
    /// Выигрыш от разделения труда: впятером каждый успевает в `5^division` раз больше.
    pub division: PerGood<f64>,
}

/// Механики, которые можно отключить, чтобы проверить их вклад.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Switches {
    pub cost_floor: bool,
    pub career_change: bool,
    pub subsistence: bool,
    pub tool_wear: bool,
    pub saving: bool,
    pub desired_income: bool,
    pub entertainment: bool,
    pub phones: bool,
    /// Голодный тратит больше обычного только на еду.
    pub hunger_budget_for_food: bool,
    /// Кому не на что есть и чей товар залежался, того робость не держит в профессии.
    pub ruined_leave: bool,
    /// В долгое дело идут, только если есть на что жить до первой продажи.
    pub living_reserve: bool,
    /// Желание выделиться тем, чего нет у знакомых.
    pub standing_out: bool,
    /// Желание не отстать от знакомых.
    pub envy: bool,
    /// Осторожность с новинкой, которой нет у знакомых.
    pub caution: bool,
    /// О новинке бот узнаёт от знакомых или случайно находит сам, а не в день её появления.
    pub news: bool,
    /// Опыт: чем дольше бот занят одним делом, тем больше успевает.
    pub skill: bool,
    /// Машины, собранные из инструментов.
    pub machines: bool,
    /// Охват: известного продавца встречают чаще, а зал артиста растёт.
    pub reach: bool,
    /// Залежавшийся товар дешевеет каждый срок, даже если для суда о цене продаж слишком мало.
    pub stale_review: bool,
    /// Простые и дорогие одежда, телефоны и выступления.
    pub quality: bool,
    /// Артист может выступать реже, но для большего зала.
    pub concerts: bool,
    /// Бот меняет надоевшую одежду на заметно лучшую, а не только занимает пустые места в гардеробе.
    pub renewal: bool,
    /// Нужда в деньгах на еду не заставляет продавать дешевле, чем нужно, чтобы на неё заработать.
    pub need_floor: bool,
    /// Остатки прошлой профессии не распродают дешевле, чем стоит оставить их себе или выбросить.
    pub leftover_floor: bool,
    /// Дома и профессия строителя.
    pub housing: bool,
    /// Мебель и профессия столяра. Без домов её негде держать.
    pub furniture: bool,
    /// Сверх мест обычного дома каждая следующая вещь нужна меньше, даже если дом большой.
    pub furniture_plenty: bool,
    /// Болезни и профессия врача.
    pub medicine: bool,
    /// Уроки и профессия учителя. Без опыта (`skill`) учить нечему.
    pub lessons: bool,
    /// Запас денег: пока его нет, бережливый сдерживает желания выше него.
    pub reserve: bool,
    /// Личный потолок: выше него бот ничего не хочет.
    pub ceiling: bool,
    /// Сёла со своими рынками и дорога между ними.
    pub distance: bool,
    /// Земля в сёлах разная.
    pub land: bool,
    /// Профессия торговца. Без расстояний (`distance`) возить некуда.
    pub traders: bool,
    /// Приезжий торговец делит с покупателем разницу цен, а не продаёт по местной.
    pub trader_discount: bool,
    /// Приезжего с товаром в селе замечают не хуже, чем самого известного местного.
    pub trader_fame: bool,
    /// Мастер может нанимать работников.
    pub firms: bool,
    /// Фирма снижает зарплату и тем, кто уже работает, а не только новым.
    pub wage_cuts: bool,
    /// Осторожный ценит верную зарплату выше неверного дохода от своего дела.
    pub wage_caution: bool,
    /// Считая, окупится ли работник, фирма учитывает и машины, которые стоит поставить на его место.
    pub place_machines: bool,
    /// Работника ищут, только если товар разбирают не один месяц, а в среднем за `firms.steady_days`.
    pub steady_hiring: bool,
    /// Фирму встречают во столько раз чаще, сколько в ней людей вместе с владельцем. Без охвата (`reach`) всех
    /// встречают одинаково, и правило ничего не даёт.
    pub firm_reach: bool,
    /// Чем больше людей в фирме работает сегодня, тем больше успевает каждый.
    pub division: bool,
}

/// Стартовые деньги бота: колоколообразное распределение, не ниже нуля.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialMoney {
    pub mean: Money,
    pub deviation: Money,
}

/// Стартовые личные запасы бота, в единицах товара. Билетов и телефонов на старте ни у кого нет.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InitialGoods {
    pub food: f64,
    pub clothes: f64,
    pub tools: f64,
    /// Размер дома, в единицах работы строителя.
    pub housing: f64,
    pub furniture: f64,
}

impl InitialGoods {
    pub fn get(&self, good: Good) -> f64 {
        match good {
            Good::Food => self.food,
            Good::Clothes => self.clothes,
            Good::Tools => self.tools,
            Good::Shows | Good::Phones | Good::Medicine | Good::Lessons | Good::Trade => 0.0,
            Good::Housing => self.housing,
            Good::Furniture => self.furniture,
        }
    }
}

/// Талант – множитель выпуска: колоколообразное распределение, не ниже `min`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Talent {
    pub mean: f64,
    pub deviation: f64,
    pub min: f64,
}

/// Амбициозность (от 0 до 1, колоколообразное распределение) и желаемый доход.
/// Цели измеряются в стоимости дневной еды.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ambition {
    pub mean: f64,
    pub deviation: f64,
    /// Цель на старте, наименьшая цель и потолок самого скромного бота.
    pub modest_goal: f64,
    /// Потолок самого амбициозного.
    pub top_goal: f64,
    /// Рост цели за удачный месяц у самого амбициозного.
    pub growth: f64,
    /// Снижение цели за неудачный месяц.
    pub decline: f64,
}

/// Значение для каждого товара.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PerGood<T> {
    pub food: T,
    pub clothes: T,
    pub tools: T,
    pub shows: T,
    pub phones: T,
    pub housing: T,
    pub furniture: T,
    pub medicine: T,
    pub lessons: T,
    pub trade: T,
}

impl<T> PerGood<T> {
    pub fn get(&self, good: Good) -> &T {
        match good {
            Good::Food => &self.food,
            Good::Clothes => &self.clothes,
            Good::Tools => &self.tools,
            Good::Shows => &self.shows,
            Good::Phones => &self.phones,
            Good::Housing => &self.housing,
            Good::Furniture => &self.furniture,
            Good::Medicine => &self.medicine,
            Good::Lessons => &self.lessons,
            Good::Trade => &self.trade,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GoodConfig {
    /// Доля ботов этой профессии на старте.
    pub initial_share: f64,
    /// Выпуск за полный день при таланте 1 и капитале 1.
    pub output: f64,
    /// Цена единицы в первый день.
    pub initial_price: f64,
    /// Продаётся только целыми штуками.
    pub whole_units: bool,
    /// Рецепт: сырьё на единицу товара.
    pub inputs: Vec<RecipeInput>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecipeInput {
    pub good: Good,
    pub amount: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Production {
    pub labor_exponent: f64,
    pub capital_exponent: f64,
    /// Капитал бота без инструментов.
    pub bare_hands: f64,
    /// Доля инструментов, которая изнашивается за полный рабочий день.
    pub tool_wear: f64,
    /// Доля выпуска, которая остаётся у совсем голодного бота.
    pub hungry_productivity: f64,
    /// При запасе на столько дней своего выпуска бот перестаёт работать.
    pub max_stock_days: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Consumption {
    pub food_per_day: f64,
    /// На сколько дней бот запасается едой.
    pub food_stock_days: f64,
    /// Гардероб, с которым потребность в одежде закрывается полностью.
    pub wardrobe: f64,
    /// Доля гардероба, которая изнашивается за день.
    pub clothes_wear: f64,
    /// Дневной минимум еды от натурального хозяйства.
    pub subsistence_food: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// Удовлетворённость на старте.
    pub initial: f64,
    /// Ниже этой удовлетворённости едой бот считается голодным.
    pub hunger_threshold: f64,
    /// С этой удовлетворённости потребность считается закрытой.
    pub threshold: f64,
    /// Насколько строго незакрытая еда ослабляет желание одежды.
    pub order: f64,
    pub food: NeedConfig,
    pub clothes: NeedConfig,
    pub housing: Taste,
    pub health: Taste,
    pub connection: NeedConfig,
    pub comfort: NeedConfig,
    pub pleasure: NeedConfig,
    pub development: NeedConfig,
    pub status: NeedConfig,
}

impl Needs {
    /// `None` – потребность закрыта настолько, насколько велик дом или насколько бот здоров, и сама не убывает.
    fn get(&self, need: Need) -> Option<&NeedConfig> {
        match need {
            Need::Food => Some(&self.food),
            Need::Clothes => Some(&self.clothes),
            Need::Housing | Need::Health => None,
            Need::Connection => Some(&self.connection),
            Need::Comfort => Some(&self.comfort),
            Need::Pleasure => Some(&self.pleasure),
            Need::Development => Some(&self.development),
            Need::Status => Some(&self.status),
        }
    }

    pub(crate) fn preference(&self, need: Need) -> f64 {
        match need {
            Need::Housing => self.housing.preference,
            Need::Health => self.health.preference,
            _ => self.get(need).map_or(0.0, |need| need.preference),
        }
    }

    pub(crate) fn decay(&self, need: Need) -> f64 {
        self.get(need).map_or(0.0, |need| need.decay)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Taste {
    /// Вес потребности при выборе между товарами.
    pub preference: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NeedConfig {
    /// Вес потребности при выборе между товарами.
    pub preference: f64,
    /// Насколько удовлетворённость падает за день.
    pub decay: f64,
    /// Насколько она растёт за день при полной норме потребления.
    pub effect: f64,
}

/// Круг общения. Связи взаимные, поэтому у некоторых знакомых чуть меньше.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Social {
    /// Знакомые рядом на карте.
    pub near: u32,
    /// Случайные знакомые далеко.
    pub far: u32,
}

/// Телефон: когда появляется, сколько служит и как его делают.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Phones {
    /// С какого дня телефоны есть в мире. Раньше нет ни товара, ни профессии.
    pub available_from: u32,
    /// Средний срок службы в днях.
    pub lifetime: f64,
    pub lifetime_deviation: f64,
    /// Удовольствие за день пользования. Связь и статус заданы в `needs`.
    pub pleasure: f64,
    /// Польза за день, ради которой бот готов копить `market.max_saving_days`. Ради меньшей копит меньше.
    pub full_want: f64,
    /// С таким запасом готовых телефонов мастер не работает.
    pub workshop_stock: f64,
    /// Через столько дней непроданный телефон считается залежалым. У других товаров – `pricing.stale_days`.
    pub stale_days: u32,
    /// За сколько дней мастер судит о своём доходе. Телефоны продаются редко, поэтому срок большой.
    pub income_days: u32,
    /// Шанс за месяц узнать о телефоне от одного знакомого, у которого он есть.
    pub friend_news: f64,
    /// Шанс за месяц найти телефон самому, у самого решительного. У остальных меньше.
    pub own_discovery: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Market {
    /// Сколько случайных продавцов видит покупатель.
    pub offers: u32,
    /// Дневной бюджет на личные покупки у сытого бота, доля его денег.
    pub daily_share: f64,
    /// То же у совсем голодного, между ними доля растёт с голодом.
    pub hungry_share: f64,
    /// Дневной бюджет на инструменты.
    pub tools_share: f64,
    /// Часть дневного бюджета, которую бот откладывает на выбранную вещь.
    pub saving_share: f64,
    /// Если за столько дней на вещь не скопить, бот на неё не копит.
    pub max_saving_days: f64,
    pub tool_payback_days: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pricing {
    pub rule: PriceRule,
    /// Наибольшее изменение цены за один пересмотр.
    pub max_step: f64,
    /// После стольких дней без единой продажи можно продавать ниже себестоимости.
    pub stale_days: u32,
    /// То же, если денег меньше, чем на столько дней еды.
    pub food_reserve_days: f64,
    /// За сколько дней усредняется доход.
    pub income_days: u32,
    pub search: SearchPricing,
    pub stock: StockPricing,
}

/// Как продавец меняет цену.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceRule {
    /// Ищет выгодную цену по продажам, выручке и ценам конкурентов.
    Search,
    /// Старое правило: каждый день по остатку на складе.
    Stock,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchPricing {
    /// Раз в сколько дней продавец пересматривает цену.
    pub review_days: PerGood<u32>,
    /// Какую долю возможного выпуска продавец считает обычными продажами.
    pub usual_sales: f64,
    /// Случайный разброс продаж n единиц – `noise * sqrt(n)`. В его пределах продажи считаются обычными.
    pub noise: f64,
    /// Пока обычные продажи за срок меньше стольких единиц, судить о цене рано.
    pub min_sales: f64,
    /// Изменение цены, когда товар берут хорошо или плохо.
    pub step: f64,
    /// Проба, когда продажи обычные, а желаемый доход не достигнут.
    pub probe_step: f64,
    /// Какая часть разницы с конкурентами добавляется к шагу.
    pub rivals_pull: f64,
    /// Цены скольких случайных конкурентов видит продавец.
    pub rivals: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StockPricing {
    /// Продавец держит запас на столько дней своего выпуска: меньше – цена растёт, больше – падает.
    pub target_stock_days: f64,
    /// Скорость реакции у каждого бота своя, равномерно между границами.
    pub min_speed: f64,
    pub max_speed: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Career {
    /// Меньшая выгода не стоит перехода: 0,2 – это 20% дохода.
    pub min_gain: f64,
    /// Выгода, при которой давление наибольшее.
    pub full_gain: f64,
    /// Вклад трудностей в давление.
    pub trouble_weight: f64,
    /// Вклад нехватки до желаемого дохода в давление.
    pub goal_weight: f64,
    /// Насколько амбициозность усиливает стремление к выгоде: множитель от `1 - вес` до `1 + вес`.
    pub ambition_weight: f64,
    /// Вероятность перехода за месяц при наибольшем давлении у бота средней амбициозности.
    pub max_chance: f64,
    pub training_days: u32,
    /// Если первую вещь делать дольше, нужны деньги на еду на весь этот срок и на учёбу.
    pub long_work_days: f64,
    /// В опустевшей профессии ждут доход во столько раз больше лучшего среднего.
    pub empty_income_factor: f64,
}

/// Опыт от 0 до 1, свой в каждой профессии.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Skill {
    /// За столько рабочих дней новичок проходит около двух третей пути к мастерству.
    pub learning_days: f64,
    /// Во сколько раз медленнее опыт забывается, чем растёт: 0,5 – вдвое.
    pub forgetting: f64,
    /// Во сколько раз больше новичка успевает мастер с полным опытом.
    pub top_skill: f64,
}

/// Машины для всех профессий, кроме артиста.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Machines {
    /// Инструментов на первую машину. Каждая следующая вдвое дороже.
    pub first_tools: f64,
    /// Во сколько раз каждая машина увеличивает выпуск.
    pub gain: f64,
    pub max: u32,
    /// Машину покупают, если она окупится за столько дней.
    pub payback_days: f64,
    /// Доля инструментов машины, которую за рабочий день нужно заменить. Без починки машина стоит.
    pub wear: f64,
    /// Доля инструментов, которая остаётся, если машину разобрать.
    pub salvage: f64,
}

/// Охват: сколько ботов могут найти продавца. У артиста во столько же раз растёт зал.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reach {
    pub start: f64,
    /// Рост за день, когда товар разбирают.
    pub growth: f64,
    /// Спад за день, когда берут плохо.
    pub fade: f64,
}

/// Качество вещей: от 1 у простой до `max`. Труд растёт вместе с ним, польза – как корень из него.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quality {
    /// Лучшее, что умеет новичок и самый опытный мастер.
    pub novice: f64,
    pub max: f64,
    /// Разницу между телефонами меньше чем во столько раз никто не замечает.
    pub noticeable: f64,
    /// Какую долю всех своих денег бот отдаст за простую вещь, если гардероб пуст.
    pub clothes_worth: f64,
    /// То же за простое выступление, если радости совсем нет.
    pub show_worth: f64,
    /// Сколько дней мастер пробует новое качество, а артист – ещё и новую частоту концертов.
    pub trial_days: u32,
    /// Первые дни пробы не считаются: распродаётся старое.
    pub settle_days: u32,
    /// На какую долю меняется качество за одну пробу.
    pub step: f64,
    /// Насколько чаще амбициозный пробует выше: шанс от `0,5 - вес / 2` до `0,5 + вес / 2`.
    pub ambition_weight: f64,
}

/// Концерт: несколько дней работы артиста ради одного большого зала.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Concerts {
    /// Реже чем раз в столько дней артист не выступает.
    pub max_days: u32,
}

/// Дом. Его размер – сколько в него вложено работы строителя.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Housing {
    /// Обычный дом: такой закрывает потребность в жилье полностью.
    pub usual_size: f64,
    /// Доля дома, которая изнашивается за год.
    pub yearly_wear: f64,
    /// За ещё одну единицу работы бот отдаст `worth * деньги / размер дома`.
    pub worth: f64,
}

/// Мебель. Остальные её правила – те же, что у одежды.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Furniture {
    /// Мест в обычном доме. В доме вдвое больше их вдвое больше.
    pub places: f64,
    /// Сколько дней служит в среднем.
    pub lifetime: f64,
    /// Какую долю всех своих денег бот отдаст за простую вещь, если дом пуст.
    pub worth: f64,
    /// Сверх обычного дома ценность умножается на `(places / число вещей) ^ plenty_power`.
    pub plenty_power: f64,
}

/// Болезнь и врач.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Medicine {
    /// Сколько раз в год заболел бы бот, который быстро выздоравливает: больной ещё раз не заболеет.
    pub illnesses_per_year: f64,
    /// За столько дней болезнь проходит сама.
    pub illness_days: f64,
    /// Какую долю выпуска отнимает болезнь в полную силу.
    pub lost_output: f64,
    /// Сколько тяжести снимает день работы врача.
    pub cured_per_day: f64,
    /// Какую долю всех своих денег бот отдаст за день врача ради самого здоровья, когда болезнь в полную силу.
    pub worth: f64,
}

/// Уроки и учитель.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lessons {
    /// Скольким дням собственной работы равен урок.
    pub work_days: f64,
    /// За сколько дней урок должен вернуть свою цену доходом.
    pub payback_days: f64,
    /// Какую долю всех своих денег бот отдаст за урок ради интереса, когда развиваться хочется в полную силу.
    pub worth: f64,
}

/// Запас денег и бережливость (от 0 до 1, колоколообразное распределение).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reserve {
    /// На сколько месяцев обычных трат на необходимое должно хватать денег.
    pub months: f64,
    /// Средняя бережливость и её разброс.
    pub frugality: f64,
    pub deviation: f64,
}

/// Личный потолок (от 1 до 12, колоколообразное распределение).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ceiling {
    pub mean: f64,
    pub deviation: f64,
}

/// Сёла: карта делится на квадраты.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Villages {
    /// Сколько сёл вдоль одной стороны карты.
    pub per_side: u32,
    /// Какую часть рабочего дня занимает одна клетка пути.
    pub road_days: f64,
    /// Сколько дней цена, по которой в селе продавали товар, остаётся ориентиром. Потом смотрят на цену по миру.
    pub price_memory: u32,
}

/// Во сколько раз местный выпуск больше обычного: равномерно между границами, своё для каждого села и товара.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Land {
    pub min: f64,
    pub max: f64,
}

/// Торговцы. Сколько груза помещается в повозку новичка, задано в `goods.trade.output`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Traders {
    /// Клеток пути за день.
    pub speed: f64,
    /// Какую долю своих денег торговец тратит на один рейс, не больше.
    pub max_stake: f64,
    /// Цены скольких случайных сёл он видит, кроме того, где стоит.
    pub villages_seen: u32,
    /// Какую часть разницы между закупочной и местной ценой он оставляет себе, приехав.
    pub margin_share: f64,
    /// Сколько места в повозке занимает единица товара.
    pub weights: Weights,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Weights {
    pub food: f64,
    pub clothes: f64,
    pub tools: f64,
    pub phones: f64,
    pub furniture: f64,
}

impl Traders {
    /// Услуги не возят, поэтому места для них не хватит никогда.
    pub(crate) fn weight(&self, good: Good) -> f64 {
        match good {
            Good::Food => self.weights.food,
            Good::Clothes => self.weights.clothes,
            Good::Tools => self.weights.tools,
            Good::Phones => self.weights.phones,
            Good::Furniture => self.weights.furniture,
            Good::Shows | Good::Housing | Good::Medicine | Good::Lessons | Good::Trade => f64::INFINITY,
        }
    }
}

/// Фирмы и наём.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Firms {
    /// Склонность к риску (от 0 до 1, колоколообразное распределение).
    pub risk: f64,
    pub deviation: f64,
    /// Какую часть дня владелец тратит на одного работника.
    pub manage_days: f64,
    /// Вероятность открыть фирму за месяц у самого амбициозного и самого склонного к риску.
    pub open_chance: f64,
    /// За сколько дней зарплату фирма держит на счёте.
    pub start_wages: f64,
    /// За сколько дней владелец судит о продажах, прежде чем искать работника.
    pub steady_days: u32,
    pub pay_days: u32,
    /// Сколько вакансий видит бот.
    pub vacancies_seen: u32,
    /// Насколько за месяц растёт ставка, если никто не пришёл, и падает, если желающих больше `crowd`.
    pub wage_raise: f64,
    pub wage_trim: f64,
    pub crowd: u32,
    /// Наибольшее снижение ставки за месяц, когда работник приносит меньше, чем получает.
    pub wage_step: f64,
    /// Сколько месяцев подряд фирма терпит невыгодного работника, а владелец – доход хуже, чем в одиночку.
    pub bad_months: u32,
    pub poor_months: u32,
    /// Через сколько дней после банкротства долг работникам списывают и сколько дней нельзя открыть новую фирму.
    pub debt_days: u32,
    pub ban_days: u32,
    /// Насколько самый осторожный обесценивает доход от своего дела.
    pub caution: f64,
    /// Раз в сколько дней безработный смотрит вакансии и насколько за месяц снижает желаемую зарплату.
    pub search_days: u32,
    pub wish_decline: f64,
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
const MAX_PRICE: f64 = 1e9;
const MAX_DAYS: f64 = 3600.0;
/// Наименьшее значение для чисел, на которые делим.
const TINY: f64 = 0.001;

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
        let ambition = &self.ambition;
        check("ambition.mean", ambition.mean, 0.0, 1.0)?;
        check("ambition.deviation", ambition.deviation, 0.0, 1.0)?;
        check("ambition.modest_goal", ambition.modest_goal, TINY, 1000.0)?;
        check("ambition.top_goal", ambition.top_goal, ambition.modest_goal, 1000.0)?;
        check("ambition.growth", ambition.growth, 0.0, 1.0)?;
        check("ambition.decline", ambition.decline, 0.0, 1.0)?;
        for good in Good::ALL {
            let key = good.key();
            check(&format!("initial_goods.{key}"), self.initial_goods.get(good), 0.0, MAX_UNITS)?;
            let config = self.goods.get(good);
            check(&format!("goods.{key}.initial_share"), config.initial_share, 0.0, 1.0)?;
            check(&format!("goods.{key}.output"), config.output, TINY, MAX_UNITS)?;
            check(&format!("goods.{key}.initial_price"), config.initial_price, 1.0, MAX_PRICE)?;
            if matches!(good, Good::Shows | Good::Phones | Good::Furniture) && !config.whole_units {
                return Err(ConfigError(format!("goods.{key}.whole_units: на части не делится")));
            }
            if good.is_hired() && config.whole_units {
                return Err(ConfigError(format!("goods.{key}.whole_units: нанимают на любую часть дня")));
            }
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

        let production = &self.production;
        check("production.labor_exponent", production.labor_exponent, 0.0, 1.0)?;
        check("production.capital_exponent", production.capital_exponent, 0.0, 0.99)?;
        check("production.bare_hands", production.bare_hands, TINY, MAX_UNITS)?;
        check("production.tool_wear", production.tool_wear, 0.0, 1.0)?;
        check("production.hungry_productivity", production.hungry_productivity, 0.0, 1.0)?;
        check("production.max_stock_days", production.max_stock_days, 1.0, MAX_DAYS)?;

        let consumption = &self.consumption;
        check("consumption.food_per_day", consumption.food_per_day, TINY, MAX_UNITS)?;
        check("consumption.food_stock_days", consumption.food_stock_days, 1.0, MAX_DAYS)?;
        check("consumption.wardrobe", consumption.wardrobe, 1.0, MAX_UNITS)?;
        check("consumption.clothes_wear", consumption.clothes_wear, 0.0001, 1.0)?;
        check("consumption.subsistence_food", consumption.subsistence_food, 0.0, consumption.food_per_day)?;

        let needs = &self.needs;
        check("needs.initial", needs.initial, 0.0, 1.0)?;
        check("needs.hunger_threshold", needs.hunger_threshold, TINY, 1.0)?;
        check("needs.threshold", needs.threshold, TINY, 1.0)?;
        check("needs.order", needs.order, 0.0, 1.0)?;
        for (name, need) in [
            ("food", &needs.food),
            ("clothes", &needs.clothes),
            ("connection", &needs.connection),
            ("comfort", &needs.comfort),
            ("pleasure", &needs.pleasure),
            ("development", &needs.development),
            ("status", &needs.status),
        ] {
            check(&format!("needs.{name}.preference"), need.preference, 0.0, 100.0)?;
            check(&format!("needs.{name}.decay"), need.decay, 0.0, 1.0)?;
            check(&format!("needs.{name}.effect"), need.effect, 0.0, 1.0)?;
        }

        check("needs.housing.preference", needs.housing.preference, 0.0, 100.0)?;
        check("needs.health.preference", needs.health.preference, 0.0, 100.0)?;

        check("social.near", self.social.near, 0, 1000)?;
        check("social.far", self.social.far, 0, 1000)?;
        let phones = &self.phones;
        check("phones.available_from", phones.available_from, 1, u32::MAX)?;
        check("phones.lifetime", phones.lifetime, 1.0, MAX_DAYS)?;
        check("phones.lifetime_deviation", phones.lifetime_deviation, 0.0, MAX_DAYS)?;
        check("phones.pleasure", phones.pleasure, 0.0, 1.0)?;
        check("phones.full_want", phones.full_want, TINY, 100.0)?;
        check("phones.workshop_stock", phones.workshop_stock, 1.0, MAX_UNITS)?;
        check("phones.stale_days", phones.stale_days, 1, MAX_DAYS as u32)?;
        check("phones.income_days", phones.income_days, 1, MAX_DAYS as u32)?;
        check("phones.friend_news", phones.friend_news, 0.0, 1.0)?;
        check("phones.own_discovery", phones.own_discovery, 0.0, 1.0)?;

        let market = &self.market;
        check("market.offers", market.offers, 1, 100)?;
        check("market.daily_share", market.daily_share, 0.0, 1.0)?;
        check("market.hungry_share", market.hungry_share, market.daily_share, 1.0)?;
        check("market.tools_share", market.tools_share, 0.0, 1.0)?;
        check("market.saving_share", market.saving_share, 0.0, 1.0)?;
        check("market.max_saving_days", market.max_saving_days, 0.0, MAX_DAYS)?;
        check("market.tool_payback_days", market.tool_payback_days, 0.0, MAX_DAYS)?;

        let pricing = &self.pricing;
        check("pricing.max_step", pricing.max_step, 0.0, 0.5)?;
        check("pricing.stale_days", pricing.stale_days, 1, MAX_DAYS as u32)?;
        check("pricing.food_reserve_days", pricing.food_reserve_days, 0.0, MAX_DAYS)?;
        check("pricing.income_days", pricing.income_days, 1, MAX_DAYS as u32)?;
        let search = &pricing.search;
        for good in Good::ALL {
            let name = format!("pricing.search.review_days.{}", good.key());
            check(&name, *search.review_days.get(good), 1, MAX_DAYS as u32)?;
        }
        check("pricing.search.usual_sales", search.usual_sales, TINY, 1.0)?;
        check("pricing.search.noise", search.noise, 0.0, 10.0)?;
        check("pricing.search.min_sales", search.min_sales, 0.0, MAX_UNITS)?;
        check("pricing.search.step", search.step, 0.0, 0.5)?;
        check("pricing.search.probe_step", search.probe_step, 0.0, 0.5)?;
        check("pricing.search.rivals_pull", search.rivals_pull, 0.0, 1.0)?;
        check("pricing.search.rivals", search.rivals, 0, 100)?;
        let stock = &pricing.stock;
        let max_target = production.max_stock_days;
        check("pricing.stock.target_stock_days", stock.target_stock_days, TINY, max_target)?;
        check("pricing.stock.min_speed", stock.min_speed, 0.0, 1.0)?;
        check("pricing.stock.max_speed", stock.max_speed, stock.min_speed, 1.0)?;

        let career = &self.career;
        check("career.min_gain", career.min_gain, 0.0, 100.0)?;
        check("career.full_gain", career.full_gain, TINY, 100.0)?;
        check("career.trouble_weight", career.trouble_weight, 0.0, 1.0)?;
        check("career.goal_weight", career.goal_weight, 0.0, 1.0)?;
        check("career.ambition_weight", career.ambition_weight, 0.0, 1.0)?;
        check("career.max_chance", career.max_chance, 0.0, 1.0)?;
        check("career.training_days", career.training_days, 1, MAX_DAYS as u32)?;
        check("career.long_work_days", career.long_work_days, 0.0, MAX_DAYS)?;
        check("career.empty_income_factor", career.empty_income_factor, 1.0, 100.0)?;

        let skill = &self.skill;
        check("skill.learning_days", skill.learning_days, 1.0, MAX_UNITS)?;
        check("skill.forgetting", skill.forgetting, 0.0, 1.0)?;
        check("skill.top_skill", skill.top_skill, 1.0, 100.0)?;
        let machines = &self.machines;
        check("machines.first_tools", machines.first_tools, 1.0, MAX_UNITS)?;
        if machines.first_tools.fract() != 0.0 {
            return Err(ConfigError("machines.first_tools: инструменты продаются только целыми".into()));
        }
        check("machines.gain", machines.gain, 1.0, 10.0)?;
        check("machines.max", machines.max, 0, 20)?;
        check("machines.payback_days", machines.payback_days, 0.0, MAX_DAYS)?;
        check("machines.wear", machines.wear, 0.0, 1.0)?;
        check("machines.salvage", machines.salvage, 0.0, 1.0)?;
        let reach = &self.reach;
        check("reach.start", reach.start, 1.0, MAX_UNITS)?;
        check("reach.growth", reach.growth, 0.0, 1.0)?;
        check("reach.fade", reach.fade, 0.0, 1.0)?;
        let quality = &self.quality;
        check("quality.max", quality.max, 1.0, 1000.0)?;
        check("quality.novice", quality.novice, 1.0, quality.max)?;
        check("quality.noticeable", quality.noticeable, 1.0, 1000.0)?;
        check("quality.clothes_worth", quality.clothes_worth, TINY, 1000.0)?;
        check("quality.show_worth", quality.show_worth, 0.0, 1000.0)?;
        check("quality.trial_days", quality.trial_days, 2, MAX_DAYS as u32)?;
        check("quality.settle_days", quality.settle_days, 0, quality.trial_days - 1)?;
        check("quality.step", quality.step, TINY, 10.0)?;
        check("quality.ambition_weight", quality.ambition_weight, 0.0, 1.0)?;
        check("concerts.max_days", self.concerts.max_days, 1, 30)?;
        let housing = &self.housing;
        check("housing.usual_size", housing.usual_size, 1.0, MAX_UNITS)?;
        check("housing.yearly_wear", housing.yearly_wear, 0.0, 1.0)?;
        check("housing.worth", housing.worth, 0.0, 1000.0)?;
        let furniture = &self.furniture;
        check("furniture.places", furniture.places, 1.0, MAX_UNITS)?;
        check("furniture.lifetime", furniture.lifetime, 1.0, MAX_DAYS)?;
        check("furniture.worth", furniture.worth, 0.0, 1000.0)?;
        check("furniture.plenty_power", furniture.plenty_power, 1.0, 10.0)?;
        let medicine = &self.medicine;
        check("medicine.illnesses_per_year", medicine.illnesses_per_year, 0.0, 360.0)?;
        check("medicine.illness_days", medicine.illness_days, 1.0, MAX_DAYS)?;
        check("medicine.lost_output", medicine.lost_output, 0.0, 1.0)?;
        check("medicine.cured_per_day", medicine.cured_per_day, TINY, 1.0)?;
        check("medicine.worth", medicine.worth, 0.0, 1000.0)?;
        let lessons = &self.lessons;
        check("lessons.work_days", lessons.work_days, 0.0, skill.learning_days)?;
        check("lessons.payback_days", lessons.payback_days, 0.0, MAX_DAYS)?;
        check("lessons.worth", lessons.worth, 0.0, 1000.0)?;
        let reserve = &self.reserve;
        check("reserve.months", reserve.months, 0.0, MAX_DAYS / 30.0)?;
        check("reserve.frugality", reserve.frugality, 0.0, 1.0)?;
        check("reserve.deviation", reserve.deviation, 0.0, 1.0)?;
        check("ceiling.mean", self.ceiling.mean, LOWEST_CEILING, TOP_LEVEL)?;
        check("ceiling.deviation", self.ceiling.deviation, 0.0, TOP_LEVEL)?;
        let villages = &self.villages;
        check("villages.per_side", villages.per_side, 1, 15)?;
        check("villages.road_days", villages.road_days, 0.0, 1.0)?;
        check("villages.price_memory", villages.price_memory, 1, MAX_DAYS as u32)?;
        check("land.min", self.land.min, 0.01, 100.0)?;
        check("land.max", self.land.max, self.land.min, 100.0)?;
        let traders = &self.traders;
        check("traders.speed", traders.speed, TINY, MAX_UNITS)?;
        check("traders.max_stake", traders.max_stake, 0.0, 1.0)?;
        check("traders.villages_seen", traders.villages_seen, 0, 224)?;
        check("traders.margin_share", traders.margin_share, 0.0, 1.0)?;
        for good in Good::ALL.into_iter().filter(|good| good.is_carried()) {
            check(&format!("traders.weights.{}", good.key()), traders.weight(good), TINY, MAX_UNITS)?;
        }
        let firms = &self.firms;
        check("firms.risk", firms.risk, 0.0, 1.0)?;
        check("firms.deviation", firms.deviation, 0.0, 1.0)?;
        check("firms.manage_days", firms.manage_days, TINY, 1.0)?;
        check("firms.open_chance", firms.open_chance, 0.0, 1.0)?;
        check("firms.start_wages", firms.start_wages, 0.0, MAX_DAYS)?;
        check("firms.steady_days", firms.steady_days, 1, MAX_DAYS as u32)?;
        check("firms.pay_days", firms.pay_days, 1, MAX_DAYS as u32)?;
        check("firms.vacancies_seen", firms.vacancies_seen, 1, 100)?;
        check("firms.wage_raise", firms.wage_raise, 0.0, 1.0)?;
        check("firms.wage_trim", firms.wage_trim, 0.0, 0.5)?;
        check("firms.wage_step", firms.wage_step, 0.0, 0.9)?;
        check("firms.bad_months", firms.bad_months, 1, 1000)?;
        check("firms.poor_months", firms.poor_months, 1, 1000)?;
        check("firms.debt_days", firms.debt_days, 1, MAX_DAYS as u32)?;
        check("firms.ban_days", firms.ban_days, 0, MAX_DAYS as u32)?;
        check("firms.caution", firms.caution, 0.0, 1.0)?;
        check("firms.search_days", firms.search_days, 1, MAX_DAYS as u32)?;
        check("firms.wish_decline", firms.wish_decline, 0.0, 1.0)?;
        for good in Good::ALL {
            check(&format!("division.{}", good.key()), *self.division.get(good), 0.0, 1.0)?;
        }
        if self.switches.traders && !self.switches.distance {
            return Err(ConfigError(
                "switches.traders: без расстояний (switches.distance) возить некуда".into(),
            ));
        }
        if self.goods.trade.initial_share > 0.0 && !self.switches.traders {
            return Err(ConfigError("goods.trade.initial_share: торговцы выключены".into()));
        }
        if self.switches.furniture && !self.switches.housing {
            return Err(ConfigError(
                "switches.furniture: без домов (switches.housing) мебель негде держать".into(),
            ));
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

/// Настройки по умолчанию для тестов ядра. Деньги – в прежних единицах, по 100 на монету: на старте у бота
/// в среднем 100 000, а еда стоит 250. Так суммы в тестах короче, а правила от размера единицы не зависят.
#[cfg(test)]
pub(crate) fn default_config() -> WorldConfig {
    let mut config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
    config.initial_money.mean /= 1000;
    config.initial_money.deviation /= 1000;
    let goods = &mut config.goods;
    for good in [
        &mut goods.food,
        &mut goods.clothes,
        &mut goods.tools,
        &mut goods.shows,
        &mut goods.phones,
        &mut goods.housing,
        &mut goods.furniture,
        &mut goods.medicine,
        &mut goods.lessons,
        &mut goods.trade,
    ] {
        good.initial_price /= 1000.0;
    }
    // Старые правила проще проверять на одном рынке для всех.
    let switches = &mut config.switches;
    (switches.distance, switches.land, switches.traders) = (false, false, false);
    (switches.firms, switches.division) = (false, false);
    config
}

/// Мир с сёлами, разной землёй и торговцами.
#[cfg(test)]
pub(crate) fn village_config() -> WorldConfig {
    let mut config = default_config();
    let switches = &mut config.switches;
    (switches.distance, switches.land, switches.traders) = (true, true, true);
    config
}

/// То же, но с работниками во всех профессиях с первого дня.
#[cfg(test)]
pub(crate) fn mixed_config() -> WorldConfig {
    let mut config = default_config();
    config.goods.food.initial_share = 0.4;
    config.goods.clothes.initial_share = 0.4;
    config.goods.tools.initial_share = 0.2;
    config
}
