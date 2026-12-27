//! Показатели мира. Потоки копятся с начала месяца, остатки берутся на конец дня.

use serde::{Deserialize, Serialize};

use crate::firms::ClosureReason;
use crate::goods::{Qty, to_units, total_units};
use crate::level::{LOWEST_CEILING, TOP_LEVEL};
use crate::market::{Purchase, Sales};
use crate::math::ln;
use crate::needs::Need;
use crate::{DAYS_PER_MONTH, Good, Money, World};

/// На сколько равных промежутков делится каждая черта от 0 до 1.
pub const TRAIT_GROUPS: usize = 5;

/// Какую часть товара должны вместе делать «главные» мастера.
const MAIN_SHARE: f64 = 0.8;

/// Показатели мира на конец дня. Выпуск, продажи и доходы – с начала месяца.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Stats {
    pub day: u32,
    pub money_supply: i128,
    pub money_gini: f64,
    /// Доля денег у самых богатых 10% ботов.
    pub top10_money_share: f64,
    /// Средняя за месяц доля голодных ботов.
    pub hungry_share: f64,
    /// Еда от натурального хозяйства, в выпуск не входит.
    pub foraged_food: f64,
    /// Какую долю всех денег тратят за день, в среднем за месяц.
    pub turnover: f64,
    /// Телефоны, которые за месяц сменили на лучшие, хотя они ещё работали.
    pub phones_replaced: u32,
    /// Боты с работающим телефоном.
    pub phone_owners: u32,
    /// Боты, которые знают о телефоне.
    pub phone_known: u32,
    /// Мест в самом большом зале и зрителей в день у самого популярного артиста.
    pub largest_hall: f64,
    pub largest_audience: f64,
    /// Дома и мебель пяти равных частей ботов по деньгам, от бедных к богатым. `None` – домов в мире нет.
    pub homes: Option<[HomeStats; WEALTH_GROUPS]>,
    /// Как живут пять равных частей ботов по деньгам, от бедных к богатым.
    pub life: [LifeStats; WEALTH_GROUPS],
    /// По порядку `Good::ALL`.
    pub goods: [GoodStats; Good::COUNT],
    /// `None` – сёл в мире нет, рынок один на всех.
    pub trade: Option<TradeStats>,
    /// `None` – фирм в мире нет.
    pub firms: Option<FirmStats>,
    /// От самых нерешительных к самым решительным.
    pub resolve_groups: [TraitStats; TRAIT_GROUPS],
    /// От самых скромных к самым амбициозным. Крайние группы малы: характер распределён колоколом.
    pub ambition_groups: [TraitStats; TRAIT_GROUPS],
    /// От самых независтливых к самым завистливым.
    pub envy_groups: [TraitStats; TRAIT_GROUPS],
    /// От самых расточительных к самым бережливым.
    pub frugality_groups: [TraitStats; TRAIT_GROUPS],
    /// От самого низкого личного потолка к самому высокому.
    pub ceiling_groups: [TraitStats; TRAIT_GROUPS],
}

/// Сёла и торговля между ними.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct TradeStats {
    /// За месяц торговцы закупили товара на такую долю от всего, что куплено для себя.
    pub resold: f64,
    /// Торговцы, которые сейчас в дороге.
    pub on_road: u32,
    /// Насколько сёла расходятся в цене за месяц, с поправкой на качество: стандартное отклонение логарифма.
    /// `None` – товар не возят или его продавали меньше чем в трёх сёлах.
    pub spread: [Option<f64>; Good::COUNT],
    /// Деньги на жителя в самом бедном и в самом богатом селе.
    pub poorest_village: f64,
    pub richest_village: f64,
}

/// Фирмы и работа. Деньги – за день.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct FirmStats {
    /// Фирмы, где есть хотя бы один работник, хотя бы два, и сколько работников в самой большой.
    pub firms: u32,
    pub teams: u32,
    pub largest: u32,
    pub vacancies: u32,
    /// Работники всех фирм.
    pub hired: u32,
    /// Уволенные без дела: сейчас и средняя за месяц доля ботов.
    pub jobless: u32,
    pub jobless_share: f64,
    /// Мастера, которые могли бы нанять: у кого товар разбирают сейчас и у кого ещё и в среднем за
    /// `firms.steady_days`.
    pub busy: u32,
    pub steadily_busy: u32,
    /// Своё дело приносит меньше, чем стоит еда.
    pub poor_masters: u32,
    /// Открыто за месяц и закрыто, по порядку `ClosureReason::ALL`.
    pub opened: u32,
    pub closed: [u32; ClosureReason::ALL.len()],
    /// Средняя зарплата работника и то, что он приносит.
    pub wage: f64,
    pub contribution: f64,
    /// Во сколько раз больше успевает каждый в фирмах, вместе с владельцами: в среднем на человека и там, где
    /// больше всего. `None` – никто не нанят.
    pub speedup: Option<f64>,
    pub best_speedup: Option<f64>,
    /// Доля зарплат в выручке фирм за месяц. `None` – выручки не было.
    pub wage_share: Option<f64>,
    /// Деньги на счетах фирм, долги разорившихся перед работниками и сколько таких долгов списано за месяц.
    pub money: i128,
    pub debts: i128,
    pub written_off: i128,
}

/// Меньше сёл с продажами – и разброс цен не измерить.
const MIN_PRICED_VILLAGES: usize = 3;

/// Среднее на одного бота в конец дня.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct LifeStats {
    /// Уровень жизни и уровень, которого бот хочет.
    pub level: f64,
    pub desired: f64,
    /// Насколько закрыт запас денег, от 0 до 1.
    pub reserve: f64,
    /// Тяжесть болезней, от 0 до 1.
    pub illness: f64,
}

/// Как живёт часть ботов, в среднем на бота.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct HomeStats {
    /// Размер дома в долях обычного.
    pub size: f64,
    pub furniture: f64,
}

/// Товар и профессия, которая его делает.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct GoodStats {
    /// Средняя цена проданной единицы, без продаж – последняя известная. `None` – товара в мире ещё нет, а у
    /// торговли своей цены не бывает.
    pub price: Option<f64>,
    /// Цены, которые просят работники профессии в конец дня. `None` – никто не работает.
    pub asked: Option<PriceSpread>,
    pub output: f64,
    pub sales: f64,
    /// Все, кто работает в профессии, вместе с нанятыми.
    pub workers: u32,
    /// Из них нанятые.
    pub hired: u32,
    pub trainees: u32,
    /// Сколько самых крупных мастеров вместе дают 80% товара за месяц. У артистов – 80% проданных билетов.
    pub main_makers: u32,
    /// Средний опыт и охват работников, без учеников.
    pub skill: f64,
    pub reach: f64,
    /// Собранные машины у всех работников.
    pub machines: u32,
    /// Что покупали за месяц. `None` – не покупали или у товара нет качества.
    pub quality: Option<QualityStats>,
}

/// Качество проданных за месяц вещей.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct QualityStats {
    pub mean: f64,
    /// Самая простая и самая дорогая по качеству десятая часть.
    pub simple: Tier,
    pub fine: Tier,
    /// Среднее качество у каждой пятой части ботов по деньгам, от бедных к богатым.
    pub fifths: [Option<f64>; WEALTH_GROUPS],
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Tier {
    pub quality: f64,
    pub price: f64,
}

/// На сколько равных частей делят ботов по деньгам.
pub const WEALTH_GROUPS: usize = 5;

/// Какая часть проданного считается самой простой и какая – самой дорогой.
const EDGE_SHARE: f64 = 0.1;

impl QualityStats {
    /// `None` – ничего не купили.
    pub fn of(purchases: &[Purchase]) -> Option<Self> {
        // Сортируем короткие записи, а не ссылки: за год покупок сотни тысяч.
        let bought = purchases.iter().filter(|purchase| purchase.qty > 0);
        let mut sorted: Vec<Bought> = bought
            .map(|purchase| Bought {
                quality: purchase.quality,
                units: to_units(purchase.qty),
                cost: purchase.cost as f64,
                fifth: purchase.fifth,
            })
            .collect();
        if sorted.is_empty() {
            return None;
        }
        sorted.sort_by(|a, b| a.quality.total_cmp(&b.quality));
        let average = |sums: (f64, f64)| (sums.0 > 0.0).then_some(sums.1 / sums.0);
        let (mut all, mut fifths) = ((0.0, 0.0), [(0.0, 0.0); WEALTH_GROUPS]);
        for bought in &sorted {
            for sums in [&mut all, &mut fifths[usize::from(bought.fifth)]] {
                sums.0 += bought.units;
                sums.1 += bought.units * bought.quality;
            }
        }
        Some(Self {
            mean: average(all)?,
            simple: Tier::edge(sorted.iter(), all.0),
            fine: Tier::edge(sorted.iter().rev(), sorted.iter().rev().map(|bought| bought.units).sum()),
            fifths: fifths.map(average),
        })
    }
}

/// Что нужно знать о покупке, чтобы посчитать средние.
struct Bought {
    quality: f64,
    units: f64,
    cost: f64,
    fifth: u8,
}

impl Tier {
    /// Среднее по первым `EDGE_SHARE` штук из `all`. Покупка на границе входит частью.
    fn edge<'a>(sorted: impl Iterator<Item = &'a Bought>, all: f64) -> Self {
        let wanted = all * EDGE_SHARE;
        let (mut left, mut quality, mut cost) = (wanted, 0.0, 0.0);
        for bought in sorted {
            let taken = bought.units.min(left);
            quality += taken * bought.quality;
            cost += taken / bought.units * bought.cost;
            left -= taken;
            if left <= 0.0 {
                break;
            }
        }
        Self { quality: quality / wanted, price: cost / wanted }
    }
}

/// Разброс цен у продавцов одного товара.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct PriceSpread {
    /// Десятая часть продавцов просит не больше этой цены.
    pub low: f64,
    pub median: f64,
    /// Десятая часть продавцов просит не меньше этой цены.
    pub high: f64,
}

/// Средние на одного бота группы с похожим характером.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct TraitStats {
    pub bots: u32,
    pub money: f64,
    /// Дневной доход: выручка и свой товар, взятый себе, минус износ инструментов.
    pub income: f64,
    /// Едой и одеждой, от 0 до 1.
    pub satisfaction: f64,
    /// Удовольствиями, от 0 до 1.
    pub pleasure: f64,
    /// Связью, от 0 до 1.
    pub connection: f64,
    /// Статусом, от 0 до 1.
    pub status: f64,
    /// Уровень жизни.
    pub level: f64,
    /// Средняя за месяц доля голодных.
    pub hungry_share: f64,
    /// Боты с работающим телефоном.
    pub phone_owners: u32,
    /// Число переходов всей группы за месяц.
    pub career_changes: u32,
}

/// Потоки с начала месяца.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(crate) struct MonthTotals {
    days: u32,
    output: [i128; Good::COUNT],
    /// Сколько товара дал каждый бот: `made[товар][бот]`. У артиста – проданные билеты.
    made: [Vec<Qty>; Good::COUNT],
    foraged_food: i128,
    sales: [Sales; Good::COUNT],
    hungry_bot_days: u64,
    resolve: GroupTotals,
    ambition: GroupTotals,
    envy: GroupTotals,
    frugality: GroupTotals,
    ceiling: GroupTotals,
    phones_replaced: i128,
    /// Пятая часть по деньгам на начало месяца, для каждого бота.
    fifth: Vec<u8>,
    /// Покупки вещей, у которых бывает качество. Их видно в `sales`, поэтому в отпечаток они не входят.
    #[serde(skip)]
    purchases: Vec<Purchase>,
    /// Продажи в каждом селе: выручка и единицы, пересчитанные на качество 1. И закупки торговцев. Только для
    /// показателей.
    #[serde(skip)]
    village_sales: Vec<[(f64, f64); Good::COUNT]>,
    #[serde(skip)]
    resold: f64,
    jobless_bot_days: u64,
    pub firms_opened: u32,
    firms_closed: [u32; ClosureReason::ALL.len()],
    /// Начислено работникам и выручено фирмами.
    pub wages: f64,
    pub firm_revenue: f64,
    pub written_off: i128,
}

impl MonthTotals {
    pub fn fifth_of(&self, bot: usize) -> u8 {
        self.fifth.get(bot).copied().unwrap_or(0)
    }
}

/// То же по группам одной черты.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
struct GroupTotals {
    income: [f64; TRAIT_GROUPS],
    hungry_bot_days: [u32; TRAIT_GROUPS],
    career_changes: [u32; TRAIT_GROUPS],
}

impl World {
    pub(crate) fn start_month_if_needed(&mut self) {
        if self.day % DAYS_PER_MONTH == 1 {
            self.month = MonthTotals { fifth: self.wealth_fifths(), ..MonthTotals::default() };
        }
    }

    fn wealth_fifths(&self) -> Vec<u8> {
        let money = self.bot_wealth();
        let mut order: Vec<usize> = (0..money.len()).collect();
        order.sort_by_key(|&bot| money[bot]);
        let mut fifths = vec![0; money.len()];
        for (place, &bot) in order.iter().enumerate() {
            fifths[bot] = (place * WEALTH_GROUPS / order.len()) as u8;
        }
        fifths
    }

    pub(crate) fn record_day(&mut self) {
        self.month.days += 1;
        for good in Good::ALL {
            let i = good as usize;
            self.month.output[i] += i128::from(self.goods.flows(good).produced);
            self.month.sales[i].qty += self.sales_today[i].qty;
            self.month.sales[i].revenue += self.sales_today[i].revenue;
        }
        self.month.phones_replaced += i128::from(self.goods.flows(Good::Phones).discarded);
        if self.config.switches.quality {
            let judged = self.purchases.iter().filter(|purchase| purchase.good.has_quality());
            self.month.purchases.extend(judged);
        }
        if self.config.switches.distance {
            self.month.village_sales.resize(self.villages.count, Default::default());
            for purchase in &self.purchases {
                let sold = &mut self.month.village_sales[usize::from(purchase.from)][purchase.good as usize];
                sold.0 += purchase.cost as f64;
                sold.1 += to_units(purchase.qty) * purchase.quality;
            }
            self.month.resold += self.resales.iter().map(|purchase| purchase.cost as f64).sum::<f64>();
        }
        for closure in &self.closures {
            self.month.firms_closed[closure.reason as usize] += 1;
        }
        self.month.jobless_bot_days += self.bots.jobless.iter().filter(|&&jobless| jobless).count() as u64;
        self.month.foraged_food += i128::from(self.goods.flows(Good::Food).foraged);
        self.month.made.iter_mut().for_each(|made| made.resize(self.bots.len(), 0));
        for bot in 0..self.bots.len() {
            let profession = self.bots.profession[bot];
            let made = if profession.is_service() { &self.bots.taken_today } else { &self.bots.made_today };
            self.month.made[profession as usize][bot] += made[bot];
            let hungry = u32::from(self.is_hungry(bot));
            let income = self.bots.income_today[bot];
            self.month.hungry_bot_days += u64::from(hungry);
            for (totals, group) in self.own_groups(bot) {
                totals.income[group] += income;
                totals.hungry_bot_days[group] += hungry;
            }
        }
    }

    pub(crate) fn record_career_change(&mut self, bot: usize) {
        for (totals, group) in self.own_groups(bot) {
            totals.career_changes[group] += 1;
        }
    }

    /// Группа бота по каждой черте.
    fn own_groups(&mut self, bot: usize) -> [(&mut GroupTotals, usize); 5] {
        let (bots, month) = (&self.bots, &mut self.month);
        [
            (&mut month.resolve, trait_group(bots.resolve[bot])),
            (&mut month.ambition, trait_group(bots.ambition[bot])),
            (&mut month.envy, trait_group(bots.envy[bot])),
            (&mut month.frugality, trait_group(bots.frugality[bot])),
            (&mut month.ceiling, trait_group(ceiling_share(bots.ceiling[bot]))),
        ]
    }

    fn asked_prices(&self, good: Good) -> Option<PriceSpread> {
        let mut prices: Vec<f64> =
            self.masters_of(good).into_iter().map(|bot| self.price(good, bot)).collect();
        prices.sort_by(f64::total_cmp);
        let last = prices.len().checked_sub(1)?;
        let at = |share: f64| prices[(last as f64 * share).round() as usize];
        Some(PriceSpread { low: at(0.1), median: at(0.5), high: at(0.9) })
    }

    /// Сколько ботов работает в каждой профессии, без учеников и безработных.
    pub fn workers(&self) -> [u32; Good::COUNT] {
        self.count_bots(false)
    }

    fn count_bots(&self, training: bool) -> [u32; Good::COUNT] {
        let mut counts = [0; Good::COUNT];
        for bot in 0..self.bots.len() {
            if self.is_training(bot) == training && !self.is_jobless(bot) {
                counts[self.bots.profession[bot] as usize] += 1;
            }
        }
        counts
    }

    /// Мастера и работники одной профессии.
    fn workers_of(&self, good: Good) -> Vec<usize> {
        let works = |&bot: &usize| {
            self.bots.profession[bot] == good && !self.is_training(bot) && !self.is_jobless(bot)
        };
        (0..self.bots.len()).filter(works).collect()
    }

    /// Деньги ботов вместе со счетами их фирм.
    pub fn bot_wealth(&self) -> Vec<Money> {
        (0..self.bots.len()).map(|bot| self.wealth(bot)).collect()
    }

    pub fn stats(&self) -> Stats {
        let money = self.bot_wealth();
        let bot_days = u64::from(self.month.days) * money.len() as u64;
        let (workers, trainees) = (self.count_bots(false), self.count_bots(true));
        let goods = Good::ALL.map(|good| {
            let i = good as usize;
            let sales = self.month.sales[i];
            GoodStats {
                // У торговли своей цены нет.
                price: (self.is_available(good) && good != Good::Trade)
                    .then(|| sales.average_price().unwrap_or(self.market_price[i])),
                asked: self.asked_prices(good).filter(|_| good != Good::Trade),
                output: total_units(self.month.output[i]),
                sales: total_units(sales.qty),
                workers: workers[i],
                hired: self.workers_of(good).iter().filter(|&&bot| self.employer(bot).is_some()).count()
                    as u32,
                trainees: trainees[i],
                main_makers: main_makers(&self.month.made[i]),
                skill: mean_of(&self.workers_of(good), &self.bots.skill[i]),
                reach: mean_of(&self.masters_of(good), &self.bots.reach),
                quality: QualityStats::of(
                    &self.month.purchases.iter().filter(|p| p.good == good).copied().collect::<Vec<_>>(),
                ),
                machines: self.workers_of(good).into_iter().map(|bot| self.machines(bot)).sum(),
            }
        });
        let spent: i128 = self.month.sales.iter().map(|sales| sales.revenue).sum();
        let money_days = self.ledger.issued() as f64 * f64::from(self.month.days);
        Stats {
            day: self.day,
            turnover: if spent == 0 { 0.0 } else { spent as f64 / money_days },
            phones_replaced: total_units(self.month.phones_replaced) as u32,
            money_supply: self.ledger.issued(),
            money_gini: gini(&money),
            top10_money_share: top_share(&money, 0.1),
            hungry_share: self.month.hungry_bot_days as f64 / bot_days.max(1) as f64,
            foraged_food: total_units(self.month.foraged_food),
            phone_owners: self.bots.phone_left.iter().filter(|&&days| days > 0).count() as u32,
            phone_known: (0..self.bots.len()).filter(|&bot| self.knows_phone(bot)).count() as u32,
            largest_hall: self.largest_hall(),
            largest_audience: self.month.made[Good::Shows as usize]
                .iter()
                .max()
                .map_or(0.0, |&most| total_units(i128::from(most)) / f64::from(self.month.days.max(1))),
            homes: self.is_available(Good::Housing).then(|| self.homes()),
            life: self.life(),
            goods,
            trade: self.config.switches.distance.then(|| self.trade_stats(&money, spent as f64)),
            firms: self.config.switches.firms.then(|| self.firm_stats()),
            resolve_groups: self.trait_stats(&money, &self.bots.resolve, &self.month.resolve),
            ambition_groups: self.trait_stats(&money, &self.bots.ambition, &self.month.ambition),
            envy_groups: self.trait_stats(&money, &self.bots.envy, &self.month.envy),
            frugality_groups: self.trait_stats(&money, &self.bots.frugality, &self.month.frugality),
            ceiling_groups: self.trait_stats(
                &money,
                &self.bots.ceiling.iter().map(|&ceiling| ceiling_share(ceiling)).collect::<Vec<_>>(),
                &self.month.ceiling,
            ),
        }
    }

    fn trade_stats(&self, money: &[Money], spent: f64) -> TradeStats {
        let mut villages = vec![(0.0, 0.0); self.villages.count];
        for (bot, &money) in money.iter().enumerate() {
            let village = &mut villages[self.home_village(bot)];
            *village = (village.0 + money as f64, village.1 + 1.0);
        }
        let means = villages.iter().filter(|village| village.1 > 0.0).map(|village| village.0 / village.1);
        let (poorest, richest) =
            means.fold((f64::INFINITY, 0.0), |(low, high): (f64, f64), mean| (low.min(mean), high.max(mean)));
        TradeStats {
            resold: if spent > 0.0 { self.month.resold / spent } else { 0.0 },
            on_road: (0..self.bots.len()).filter(|&bot| self.is_on_road(bot)).count() as u32,
            spread: Good::ALL.map(|good| if good.is_carried() { self.price_spread(good) } else { None }),
            poorest_village: poorest,
            richest_village: richest,
        }
    }

    fn price_spread(&self, good: Good) -> Option<f64> {
        let sold = self.month.village_sales.iter().map(|village| village[good as usize]);
        let logs: Vec<f64> =
            sold.filter(|&(_, units)| units > 0.0).map(|(revenue, units)| ln(revenue / units)).collect();
        if logs.len() < MIN_PRICED_VILLAGES {
            return None;
        }
        let mean = logs.iter().sum::<f64>() / logs.len() as f64;
        Some((logs.iter().map(|log| (log - mean) * (log - mean)).sum::<f64>() / logs.len() as f64).sqrt())
    }

    fn homes(&self) -> [HomeStats; WEALTH_GROUPS] {
        let (mut homes, mut bots) = ([HomeStats::default(); WEALTH_GROUPS], [0.0; WEALTH_GROUPS]);
        for (bot, fifth) in self.wealth_fifths().into_iter().enumerate() {
            let home = &mut homes[usize::from(fifth)];
            home.size += self.home_size(bot) / self.config.housing.usual_size;
            home.furniture += to_units(self.goods.own(Good::Furniture, bot));
            bots[usize::from(fifth)] += 1.0;
        }
        for (home, bots) in homes.iter_mut().zip(bots) {
            home.size /= f64::max(bots, 1.0);
            home.furniture /= f64::max(bots, 1.0);
        }
        homes
    }

    fn life(&self) -> [LifeStats; WEALTH_GROUPS] {
        let (mut life, mut bots) = ([LifeStats::default(); WEALTH_GROUPS], [0.0; WEALTH_GROUPS]);
        for (bot, fifth) in self.wealth_fifths().into_iter().enumerate() {
            let group = &mut life[usize::from(fifth)];
            group.level += self.level(bot);
            group.desired += self.bots.desired_level[bot];
            group.reserve += self.reserve_closed(bot);
            group.illness += self.bots.illness[bot];
            bots[usize::from(fifth)] += 1.0;
        }
        for (group, bots) in life.iter_mut().zip(bots) {
            let bots = f64::max(bots, 1.0);
            group.level /= bots;
            group.desired /= bots;
            group.reserve /= bots;
            group.illness /= bots;
        }
        life
    }

    fn firm_stats(&self) -> FirmStats {
        let mut stats = FirmStats {
            vacancies: self.vacancies().len() as u32,
            jobless: self.bots.jobless.iter().filter(|&&jobless| jobless).count() as u32,
            jobless_share: self.month.jobless_bot_days as f64
                / (u64::from(self.month.days.max(1)) * self.bots.len() as u64) as f64,
            opened: self.month.firms_opened,
            closed: self.month.firms_closed,
            wage_share: (self.month.firm_revenue > 0.0).then_some(self.month.wages / self.month.firm_revenue),
            written_off: self.month.written_off,
            ..FirmStats::default()
        };
        let mut speedups = 0.0;
        for bot in 0..self.bots.len() {
            let workers = self.staff(bot).len() as u32;
            stats.firms += u32::from(workers > 0);
            stats.teams += u32::from(workers > 1);
            stats.largest = stats.largest.max(workers);
            stats.money += i128::from(self.firm_money(bot));
            if let Some(estate) = &self.bots.estate[bot] {
                stats.debts += estate.debts.iter().map(|debt| i128::from(debt.amount)).sum::<i128>();
            }
            if self.employer(bot).is_some() {
                stats.hired += 1;
                stats.wage += self.daily_wage(bot);
            }
            if workers > 0 {
                stats.contribution += self.staff_contribution(bot);
                let speedup = self.speedup(bot);
                speedups += speedup * f64::from(workers + 1);
                stats.best_speedup = Some(stats.best_speedup.map_or(speedup, |best| best.max(speedup)));
            }
            let has_business = self.works_for_self(bot) && !self.is_training(bot);
            if has_business && self.may_hire(bot) && self.sells_well(bot) {
                stats.busy += 1;
                stats.steadily_busy += u32::from(self.sells_steadily(bot));
            }
            stats.poor_masters +=
                u32::from(has_business && self.bots.income[bot] < self.daily_food_cost(bot));
        }
        stats.speedup = (stats.firms > 0).then(|| speedups / f64::from(stats.hired + stats.firms));
        stats.wage /= f64::from(stats.hired.max(1));
        stats.contribution /= f64::from(stats.hired.max(1));
        stats
    }

    fn trait_stats(
        &self,
        money: &[Money],
        values: &[f64],
        totals: &GroupTotals,
    ) -> [TraitStats; TRAIT_GROUPS] {
        let mut groups = [TraitStats::default(); TRAIT_GROUPS];
        for (bot, &money) in money.iter().enumerate() {
            let group = &mut groups[trait_group(values[bot])];
            let satisfaction = |need: Need| self.bots.satisfaction[need as usize][bot];
            group.bots += 1;
            group.money += money as f64;
            group.satisfaction += (satisfaction(Need::Food) + satisfaction(Need::Clothes)) / 2.0;
            group.pleasure += satisfaction(Need::Pleasure);
            group.connection += satisfaction(Need::Connection);
            group.status += satisfaction(Need::Status);
            group.level += self.level(bot);
            group.phone_owners += u32::from(self.has_phone(bot));
        }
        for (i, group) in groups.iter_mut().enumerate() {
            // В маленьком мире группа может оказаться пустой.
            let bots = f64::from(group.bots.max(1));
            group.money /= bots;
            group.satisfaction /= bots;
            group.pleasure /= bots;
            group.connection /= bots;
            group.status /= bots;
            group.level /= bots;
            let bot_days = bots * f64::from(self.month.days.max(1));
            group.income = totals.income[i] / bot_days;
            group.hungry_share = f64::from(totals.hungry_bot_days[i]) / bot_days;
            group.career_changes = totals.career_changes[i];
        }
        groups
    }
}

fn mean_of(bots: &[usize], values: &[f64]) -> f64 {
    bots.iter().map(|&bot| values[bot]).sum::<f64>() / bots.len().max(1) as f64
}

/// Место потолка между самым низким и самым высоким, от 0 до 1.
fn ceiling_share(ceiling: f64) -> f64 {
    (ceiling - LOWEST_CEILING) / (TOP_LEVEL - LOWEST_CEILING)
}

fn trait_group(value: f64) -> usize {
    ((value * TRAIT_GROUPS as f64) as usize).min(TRAIT_GROUPS - 1)
}

/// Сколько самых крупных мастеров вместе дают `MAIN_SHARE` товара. 0 – товара не было.
fn main_makers(made: &[Qty]) -> u32 {
    let mut sorted: Vec<i128> = made.iter().map(|&qty| i128::from(qty)).filter(|&qty| qty > 0).collect();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let enough = sorted.iter().sum::<i128>() as f64 * MAIN_SHARE;
    let mut total = 0;
    let missing = sorted.iter().take_while(|&&qty| {
        let missing = (total as f64) < enough;
        total += qty;
        missing
    });
    missing.count() as u32
}

/// Доля суммы у самых богатых. `share` – какая часть ботов считается богатой.
fn top_share(values: &[Money], share: f64) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable_by(|a, b| b.cmp(a));
    let count = (values.len() as f64 * share).ceil() as usize;
    let total: i128 = sorted.iter().map(|&v| i128::from(v)).sum();
    let top: i128 = sorted[..count].iter().map(|&v| i128::from(v)).sum();
    if total == 0 { 0.0 } else { top as f64 / total as f64 }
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
    use crate::goods::UNIT;

    #[test]
    fn gini_of_known_cases() {
        assert_eq!(gini(&[]), 0.0);
        assert_eq!(gini(&[0, 0]), 0.0);
        assert_eq!(gini(&[5, 5, 5, 5]), 0.0);
        assert_eq!(gini(&[0, 8, 0, 0]), 0.75);
    }

    #[test]
    fn top_share_of_known_cases() {
        assert_eq!(top_share(&[0; 10], 0.1), 0.0);
        assert_eq!(top_share(&[5; 10], 0.1), 0.1);
        assert_eq!(top_share(&[1, 1, 1, 1, 1, 1, 1, 1, 1, 91], 0.1), 0.91);
    }

    /// Пятые части – по деньгам: у богатых здесь больше запас, а болеет только беднейший.
    #[test]
    fn life_is_shown_by_wealth() {
        let mut world = World::new(crate::config::default_config()).unwrap();
        world.bots.essential_spending.fill(world.ledger.issued() as f64 / 1000.0 / 180.0);
        world.bots.desired_level.fill(7.0);
        let poorest = (0..world.bots.len()).min_by_key(|&bot| world.money(bot)).unwrap();
        world.bots.illness[poorest] = 1.0;
        let life = world.stats().life;
        assert_eq!(life.map(|group| group.illness), [0.005, 0.0, 0.0, 0.0, 0.0]);
        assert!(life[4].reserve > life[0].reserve && life[4].reserve <= 1.0);
        assert!(life[4].level > life[0].level && life[0].desired == 7.0);
    }

    /// Месячные показатели складываются из дневных, а новый месяц начинается с нуля.
    #[test]
    fn monthly_flows_match_daily_movements() {
        let mut world = World::new(crate::config::mixed_config()).unwrap();
        for _ in 0..2 {
            let (mut output, mut sales, mut revenue) = (0i128, 0, 0);
            for _ in 0..DAYS_PER_MONTH {
                world.step().unwrap();
                output += i128::from(world.goods.flows(Good::Food).produced);
                sales += world.sales_today[0].qty;
                revenue += world.sales_today[0].revenue;
            }
            let stats = world.stats();
            assert_eq!(stats.goods[0].output, total_units(output));
            assert_eq!(stats.goods[0].sales, total_units(sales));
            assert_eq!(stats.goods[0].price, Some(revenue as f64 / total_units(sales)));
        }
    }

    #[test]
    fn trade_is_shown_only_for_a_world_with_villages() {
        let mut world = World::new(crate::config::mixed_config()).unwrap();
        world.step().unwrap();
        assert_eq!(world.stats().trade, None);

        let mut config = crate::config::village_config();
        config.goods.food.initial_share = 0.4;
        config.goods.clothes.initial_share = 0.5;
        config.goods.trade.initial_share = 0.1;
        let mut world = World::new(config).unwrap();
        let (mut resold, mut spent) = (0.0, 0.0);
        for _ in 0..DAYS_PER_MONTH {
            world.step().unwrap();
            resold += world.resales().iter().map(|purchase| purchase.cost as f64).sum::<f64>();
            spent += world.purchases().iter().map(|purchase| purchase.cost as f64).sum::<f64>();
        }
        let trade = world.stats().trade.unwrap();
        assert!(resold > 0.0 && (trade.resold - resold / spent).abs() < 1e-9);
        assert!(trade.spread[Good::Food as usize].unwrap() > 0.0);
        assert_eq!(trade.spread[Good::Lessons as usize], None, "учителя ездят сами");
        assert!(trade.poorest_village < trade.richest_village);
    }

    /// Голодают 300 ботов из 1000 в первый день и никто во второй.
    #[test]
    fn hungry_share_is_averaged_over_days() {
        let mut world = World::new(crate::config::default_config()).unwrap();
        let threshold = world.config.needs.hunger_threshold;
        let food = Good::Food as usize;
        world.bots.satisfaction[food].fill(threshold);
        world.bots.satisfaction[food][..300].fill(threshold - 0.01);
        world.record_day();
        assert_eq!(world.stats().hungry_share, 0.3);
        world.bots.satisfaction[food].fill(1.0);
        world.record_day();
        assert_eq!(world.stats().hungry_share, 0.15);
    }

    #[test]
    fn groups_report_income_satisfaction_and_changes() {
        let mut world = World::new(crate::config::default_config()).unwrap();
        for bot in 0..world.bots.len() {
            let group = bot % TRAIT_GROUPS;
            world.bots.resolve[bot] = (group as f64 + 0.5) / TRAIT_GROUPS as f64;
            // Амбициозность в обратном порядке: группы двух черт не должны перепутаться.
            world.bots.ambition[bot] = 1.0 - world.bots.resolve[bot];
            world.bots.envy[bot] = world.bots.resolve[bot];
            world.bots.phone_left[bot] = u32::from(group == 3);
            world.bots.satisfaction[Need::Food as usize][bot] = 1.0;
            world.bots.satisfaction[Need::Clothes as usize][bot] = group as f64 / 10.0;
        }
        for day in 1..=2 {
            for bot in 0..world.bots.len() {
                world.bots.income_today[bot] = f64::from(day) * (bot % TRAIT_GROUPS) as f64;
            }
            world.record_day();
        }
        for bot in [4, 9, 1] {
            world.change_profession(bot, Good::Clothes).unwrap();
        }
        let stats = world.stats();
        let groups = stats.resolve_groups;
        let mut ambition = stats.ambition_groups;
        ambition.reverse();
        assert_eq!(ambition, groups);
        assert_eq!(stats.envy_groups, groups);
        assert_eq!(groups.map(|group| group.phone_owners), [0, 0, 0, 200, 0]);
        for (i, group) in groups.iter().enumerate() {
            assert_eq!(group.bots, 200);
            assert!((group.income - 1.5 * i as f64).abs() < 1e-9, "среднее за два дня: {}", group.income);
            assert!((group.satisfaction - (1.0 + i as f64 / 10.0) / 2.0).abs() < 1e-9);
        }
        assert_eq!(groups.map(|group| group.career_changes), [0, 1, 0, 0, 2]);
    }

    #[test]
    fn asked_prices_show_the_spread_between_sellers() {
        let mut world = World::new(crate::config::default_config()).unwrap();
        for bot in 0..world.bots.len() {
            world.bots.price[Good::Food as usize][bot] = (bot + 1) as f64;
        }
        // Бот 0 ушёл в портные и учится, поэтому цену одежды пока никто не назначает.
        world.change_profession(0, Good::Clothes).unwrap();
        let goods = world.stats().goods;
        assert_eq!(goods[0].asked, Some(PriceSpread { low: 102.0, median: 501.0, high: 900.0 }));
        assert_eq!(goods[1].asked, None);
    }

    #[test]
    fn groups_cover_everyone() {
        let mut world = World::new(crate::config::default_config()).unwrap();
        for _ in 0..3 * DAYS_PER_MONTH {
            world.step().unwrap();
        }
        let stats = world.stats();
        let bots = world.bots.len() as u32;
        assert_eq!(stats.goods.iter().map(|g| g.workers + g.trainees).sum::<u32>(), bots);
        assert_eq!(stats.resolve_groups.iter().map(|g| g.bots).sum::<u32>(), bots);
        assert!(stats.resolve_groups.iter().all(|g| g.bots > 150), "решимость распределена равномерно");
        assert_eq!(stats.ambition_groups.iter().map(|g| g.bots).sum::<u32>(), bots);
        let money: f64 = stats.resolve_groups.iter().map(|g| g.money * f64::from(g.bots)).sum();
        assert!((money / stats.money_supply as f64 - 1.0).abs() < 1e-9);
    }

    /// Каждый бот либо работает на себя, либо нанят, либо учится, либо ищет работу.
    #[test]
    fn firm_stats_count_owners_workers_and_jobless() {
        use crate::hiring::tests::{OWNER, open, workshop};
        let mut world = workshop(10);
        open(&mut world, 100.0, 500_000);
        for bot in [1, 2, 3] {
            world.hire(bot, OWNER).unwrap();
        }
        world.dismiss(3).unwrap();
        world.bots.steady_sales[4] = 0.0;
        world.bots.sales[5] = 0.0;
        let stats = world.stats();
        let clothes = stats.goods[Good::Clothes as usize];
        assert_eq!((clothes.workers, clothes.hired), (9, 2), "безработный никого не представляет");
        let firms = stats.firms.unwrap();
        assert_eq!((firms.firms, firms.teams, firms.largest, firms.hired), (1, 1, 2, 2));
        // Шестеро сами по себе и владелец. У одного продаж нет, у другого они хороши только недавно, а продажи
        // владельца ещё не доросли до новой команды.
        assert_eq!((firms.busy, firms.steadily_busy), (6, 4));
        assert_eq!((firms.jobless, firms.vacancies, firms.money), (1, 0, 500_000));
        assert_eq!(stats.resolve_groups.iter().map(|group| group.bots).sum::<u32>(), 10);
        world.config.switches.firms = false;
        assert!(world.stats().firms.is_none());
    }

    #[test]
    fn hunger_and_ownership_of_groups_add_up() {
        let mut world = World::new(crate::config::default_config()).unwrap();
        for _ in 0..30 * DAYS_PER_MONTH {
            world.step().unwrap();
        }
        let stats = world.stats();
        assert!(stats.hungry_share > 0.0 && stats.phone_owners > 0);
        for groups in [stats.resolve_groups, stats.ambition_groups, stats.envy_groups] {
            let hungry: f64 = groups.iter().map(|group| group.hungry_share * f64::from(group.bots)).sum();
            assert!((hungry / world.bots.len() as f64 - stats.hungry_share).abs() < 1e-9);
            assert_eq!(groups.iter().map(|group| group.phone_owners).sum::<u32>(), stats.phone_owners);
        }
    }

    #[test]
    fn quality_stats_split_sales_by_edge_and_wealth() {
        let sale = |units: i64, cost: Money, quality: f64, fifth: u8| Purchase {
            good: Good::Phones,
            buyer: 0,
            seller: 1,
            qty: units * UNIT,
            cost,
            quality,
            fifth,
            from: 0,
            to: 0,
            road: 0.0,
        };
        let stats =
            QualityStats::of(&[sale(1, 900, 9.0, 4), sale(8, 1600, 2.0, 1), sale(1, 100, 1.0, 1)]).unwrap();
        assert!((stats.mean - 2.6).abs() < 1e-12);
        assert_eq!(stats.simple, Tier { quality: 1.0, price: 100.0 });
        assert_eq!(stats.fine, Tier { quality: 9.0, price: 900.0 });
        assert_eq!(stats.fifths[1], Some(17.0 / 9.0));
        assert_eq!([stats.fifths[0], stats.fifths[4]], [None, Some(9.0)]);
        assert_eq!(QualityStats::of(&[]), None);
    }
}
