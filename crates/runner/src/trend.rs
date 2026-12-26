//! Мода на телефон в одном мире: кто начал, у кого он есть и покупают ли знакомые друг за другом.

use economy_core::{DAYS_PER_YEAR, World, live_nearby};

/// Через сколько дней после появления телефона смотрим, у кого он есть.
pub const TREND_DAYS: u32 = 2 * DAYS_PER_YEAR;

/// Покупки с разницей не больше месяца считаем близкими.
const CLOSE_DAYS: u32 = 30;

/// Дополнительное окно: новость идёт от знакомого к знакомому месяцами, а не за один.
const LONG_CLOSE_DAYS: u32 = 180;

/// В какие дни волны смотрим, есть ли у знакомых владельцев свой телефон.
const CIRCLE_DAYS: [u32; 2] = [DAYS_PER_YEAR / 2, DAYS_PER_YEAR];

/// Какая часть покупателей считается зачинателями.
const LEADERS_SHARE: f64 = 0.1;

/// Когда каждый бот впервые купил телефон и что было через два года после его появления.
pub struct TrendDiary {
    first_phone: Vec<Option<u32>>,
    check_day: u32,
    owners: Vec<bool>,
    circles: [Option<f64>; 2],
}

/// Показатели моды одного мира. `None` – телефонов не покупали или до проверки не дожили.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trend {
    /// Сколько ботов хоть раз купили телефон.
    pub buyers: usize,
    pub leaders: Option<Leaders>,
    pub spread: Option<Spread>,
    /// Во сколько раз чаще знакомый владельца сам имеет телефон, чем любой другой бот: через полгода
    /// и через год после появления телефона. 1 – знакомство ни при чём.
    pub circles: [Option<f64>; 2],
}

/// Первые 10% покупателей: насколько их черты в среднем выше, чем у всех ботов.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Leaders {
    pub ambition: f64,
    pub resolve: f64,
    pub envy: f64,
}

/// Через два года после появления телефона.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spread {
    /// Доля владельцев среди всех, среди самой завистливой пятой части и среди самой независтливой.
    pub owners: f64,
    pub envious_owners: f64,
    pub calm_owners: f64,
    /// Во сколько раз чаще пара соседей-знакомых впервые купила телефон с разницей до месяца, чем любая
    /// пара покупателей. Число владельцев в мирах разное, поэтому считаем только покупателей.
    pub near: f64,
    /// То же для знакомых, живущих далеко.
    pub far: f64,
    /// Как `near`, но с разницей до полугода.
    pub near_long: f64,
}

impl TrendDiary {
    pub fn new(world: &World) -> Self {
        let first_phone = vec![None; world.bot_professions().len()];
        let check_day = world.config().phones.available_from - 1 + TREND_DAYS;
        Self { first_phone, check_day, owners: Vec::new(), circles: [None; 2] }
    }

    pub fn record(&mut self, world: &World) {
        for (bot, first) in self.first_phone.iter_mut().enumerate() {
            if first.is_none() && world.has_phone(bot) {
                *first = Some(world.day());
            }
        }
        let start = world.config().phones.available_from - 1;
        for (circle, days) in self.circles.iter_mut().zip(CIRCLE_DAYS) {
            if world.day() == start + days {
                let owns: Vec<bool> = (0..self.first_phone.len()).map(|bot| world.has_phone(bot)).collect();
                *circle = friends_own(&owns, |bot| world.friends(bot));
            }
        }
        if world.day() == self.check_day {
            self.owners = (0..self.first_phone.len()).map(|bot| world.has_phone(bot)).collect();
        }
    }

    pub fn first_phone(&self, bot: usize) -> Option<u32> {
        self.first_phone[bot]
    }

    pub fn finish(&self, world: &World) -> Trend {
        Trend {
            buyers: self.first_phone.iter().flatten().count(),
            leaders: self.leaders(world),
            spread: self.spread(world),
            circles: self.circles,
        }
    }

    fn leaders(&self, world: &World) -> Option<Leaders> {
        let everyone: Vec<usize> = (0..self.first_phone.len()).collect();
        let mut buyers: Vec<(u32, usize)> =
            everyone.iter().filter_map(|&bot| Some((self.first_phone[bot]?, bot))).collect();
        buyers.sort_unstable();
        buyers.truncate((buyers.len() as f64 * LEADERS_SHARE).ceil() as usize);
        let first: Vec<usize> = buyers.into_iter().map(|(_, bot)| bot).collect();
        let above = |value: fn(&World, usize) -> f64| {
            let mean = |bots: &[usize]| average(bots.iter().map(|&bot| value(world, bot)));
            Some(mean(&first)? - mean(&everyone)?)
        };
        Some(Leaders {
            ambition: above(|world, bot| world.bot(bot).ambition)?,
            resolve: above(|world, bot| world.bot(bot).resolve)?,
            envy: above(|world, bot| world.bot(bot).envy)?,
        })
    }

    fn spread(&self, world: &World) -> Option<Spread> {
        let mut by_envy: Vec<usize> = (0..self.owners.len()).collect();
        by_envy.sort_by(|&a, &b| world.bot(a).envy.total_cmp(&world.bot(b).envy));
        let fifth = by_envy.len() / 5;
        let share = |bots: &[usize]| average(bots.iter().map(|&bot| f64::from(u8::from(self.owners[bot]))));
        let bought: Vec<Option<u32>> =
            self.first_phone.iter().map(|day| day.filter(|&day| day <= self.check_day)).collect();
        let (near, far) = closeness(&bought, CLOSE_DAYS, |bot| world.friends(bot))?;
        let (near_long, _) = closeness(&bought, LONG_CLOSE_DAYS, |bot| world.friends(bot))?;
        Some(Spread {
            owners: share(&by_envy)?,
            envious_owners: share(&by_envy[by_envy.len() - fifth..])?,
            calm_owners: share(&by_envy[..fifth])?,
            near,
            far,
            near_long,
        })
    }
}

/// Насколько чаще знакомые покупали почти одновременно, чем любые два покупателя: рядом и далеко.
fn closeness<'a>(
    bought: &[Option<u32>],
    window: u32,
    friends: impl Fn(usize) -> &'a [u32],
) -> Option<(f64, f64)> {
    let is_close = |a: u32, b: u32| f64::from(u8::from(a.abs_diff(b) <= window));
    let days: Vec<u32> = bought.iter().flatten().copied().collect();
    let pairs = days.iter().enumerate().flat_map(|(i, &a)| days[..i].iter().map(move |&b| (a, b)));
    let any = average(pairs.map(|(a, b)| is_close(a, b))).filter(|&share| share > 0.0)?;
    let known = |nearby: bool| {
        let pairs =
            (0..bought.len()).flat_map(|bot| friends(bot).iter().map(move |&friend| (bot, friend as usize)));
        // Каждую пару берём один раз.
        let pairs = pairs.filter(|&(a, b)| a < b && live_nearby(a, b, bought.len()) == nearby);
        average(pairs.filter_map(|(a, b)| Some(is_close(bought[a]?, bought[b]?))))
    };
    Some((known(true)? / any, known(false)? / any))
}

/// Доля владельцев среди знакомых владельцев, делённая на долю владельцев среди всех остальных ботов.
fn friends_own<'a>(owns: &[bool], friends: impl Fn(usize) -> &'a [u32]) -> Option<f64> {
    let has = |bot: usize| f64::from(u8::from(owns[bot]));
    let owners: Vec<usize> = (0..owns.len()).filter(|&bot| owns[bot]).collect();
    if owners.len() < 2 {
        return None;
    }
    let among_friends =
        average(owners.iter().flat_map(|&bot| friends(bot).iter().map(|&friend| has(friend as usize))))?;
    // Самого себя владелец в знакомых не встретит.
    let among_all = (owners.len() - 1) as f64 / (owns.len() - 1) as f64;
    Some(among_friends / among_all)
}

fn average(values: impl Iterator<Item = f64>) -> Option<f64> {
    let (count, sum) = values.fold((0u32, 0.0), |(count, sum), value| (count + 1, sum + value));
    (count > 0).then(|| sum / f64::from(count))
}

#[cfg(test)]
mod tests {
    use super::*;
    use economy_core::WorldConfig;
    use economy_core::rng::{Purpose, Rng};

    fn world() -> World {
        World::new(WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap()).unwrap()
    }

    #[test]
    fn leaders_are_the_first_tenth_of_buyers() {
        let world = world();
        let mut diary = TrendDiary::new(&world);
        assert_eq!(diary.finish(&world), Trend::default());
        let mut by_ambition: Vec<usize> = (0..1000).collect();
        by_ambition.sort_by(|&a, &b| world.bot(b).ambition.total_cmp(&world.bot(a).ambition));
        // Покупают от самых амбициозных к самым скромным, но только половина ботов.
        for (order, &bot) in by_ambition[..500].iter().enumerate() {
            diary.first_phone[bot] = Some(1000 + order as u32);
        }
        let trend = diary.finish(&world);
        assert_eq!(trend.buyers, 500);
        let mean =
            |bots: &[usize]| bots.iter().map(|&bot| world.bot(bot).ambition).sum::<f64>() / bots.len() as f64;
        let expected = mean(&by_ambition[..50]) - mean(&by_ambition);
        assert!((trend.leaders.unwrap().ambition - expected).abs() < 1e-9);
        assert_eq!(trend.spread, None, "до проверки не дожили");
    }

    #[test]
    fn closeness_compares_friends_with_random_buyers() {
        let world = world();
        let ratio = |day: &dyn Fn(usize) -> u32| {
            let bought: Vec<Option<u32>> = (0..1000).map(|bot| Some(day(bot))).collect();
            closeness(&bought, CLOSE_DAYS, |bot| world.friends(bot)).unwrap()
        };
        assert_eq!(ratio(&|_| 800), (1.0, 1.0), "все сразу – знакомство ни при чём");
        // Мода идёт полосой по карте: ряд за рядом.
        let (near, far) = ratio(&|bot| 800 + 20 * (bot / 32) as u32);
        assert!(near > 4.0 && far < 1.0, "{near} {far}");
        // Дни вперемешку: соседи не ближе остальных.
        let (near, far) =
            ratio(&|bot| 800 + (Rng::new(1, 0, bot as u32, Purpose::InitialMoney).uniform() * 640.0) as u32);
        assert!((near - 1.0).abs() < 0.15 && (far - 1.0).abs() < 0.3, "{near} {far}");
    }

    #[test]
    fn nobody_bought_means_no_closeness() {
        assert_eq!(closeness(&[None; 20], CLOSE_DAYS, |_| &[]), None);
    }

    /// Дневник моды в живом мире: первые покупки не раньше появления телефона, владельцы сходятся с ядром.
    #[test]
    fn diary_follows_the_world() {
        let mut world = world();
        let mut diary = TrendDiary::new(&world);
        diary.check_day = 990;
        for _ in 0..990 {
            world.step().unwrap();
            diary.record(&world);
        }
        let spread = diary.finish(&world).spread.unwrap();
        assert_eq!((spread.owners * 1000.0).round() as u32, world.stats().phone_owners);
        assert!(diary.first_phone.iter().flatten().all(|&day| (721..=990).contains(&day)));
    }

    /// Телефоны вразброс дают около 1, телефоны сплошным пятном на карте – намного больше.
    #[test]
    fn friends_of_owners_own_more_often_in_patches() {
        let world = world();
        let ratio = |owns: &dyn Fn(usize) -> bool| {
            let owns: Vec<bool> = (0..1000).map(owns).collect();
            friends_own(&owns, |bot| world.friends(bot))
        };
        let random = |bot: usize| Rng::new(1, 0, bot as u32, Purpose::InitialMoney).uniform() < 0.3;
        assert!((ratio(&random).unwrap() - 1.0).abs() < 0.1, "{:?}", ratio(&random));
        assert!(ratio(&|bot| bot < 200).unwrap() > 3.0);
        assert!((ratio(&|_| true).unwrap() - 1.0).abs() < 1e-12);
        assert_eq!(ratio(&|_| false), None);
    }
}
