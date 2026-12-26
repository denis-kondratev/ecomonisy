//! Круг общения (раздел 4 описания): знакомые рядом на карте и несколько далеко. Связи взаимные и постоянные.

use crate::WorldConfig;
use crate::rng::{Purpose, Rng};

/// Сколько раз пробуем пристроить тех, кому не досталось далёкого знакомого.
const FAR_ROUNDS: u32 = 10;

/// Живут ли боты рядом. Случайных знакомых ищут не ближе четверти карты.
pub fn live_nearby(a: usize, b: usize, population: usize) -> bool {
    distance2(a, b, population) < (map_side(population) / 4).pow(2)
}

/// Место бота на карте: столбец и ряд. Боты стоят квадратом по порядку номеров, так же их рисует 3D-сцена.
fn map_position(bot: usize, population: usize) -> (usize, usize) {
    let side = map_side(population);
    (bot % side, bot / side)
}

pub(crate) fn map_side(population: usize) -> usize {
    let side = population.isqrt();
    if side * side < population { side + 1 } else { side }
}

/// Село бота: карта делится на `per_side` полос вдоль и поперёк. Сёла идут по рядам, как и боты.
pub(crate) fn map_village(bot: usize, population: usize, per_side: usize) -> usize {
    let (column, row) = map_position(bot, population);
    let side = map_side(population);
    row * per_side / side * per_side + column * per_side / side
}

/// Квадрат расстояния на карте.
fn distance2(a: usize, b: usize, population: usize) -> usize {
    let ((ax, ay), (bx, by)) = (map_position(a, population), map_position(b, population));
    ax.abs_diff(bx).pow(2) + ay.abs_diff(by).pow(2)
}

/// Знакомые каждого бота по возрастанию номеров.
pub(crate) fn acquaint(config: &WorldConfig) -> Vec<Vec<u32>> {
    let mut friends = vec![Vec::new(); config.population as usize];
    meet_neighbours(&mut friends, config);
    meet_far_away(&mut friends, config);
    friends.iter_mut().for_each(|friends| friends.sort_unstable());
    friends
}

/// Знакомятся от ближних пар к дальним, пока у обоих есть место. На равном расстоянии решает случай.
fn meet_neighbours(friends: &mut [Vec<u32>], config: &WorldConfig) {
    let population = friends.len();
    let near = config.social.near as usize;
    let side = map_side(population);
    // В таком квадрате соседей раза в четыре больше, чем нужно. Больше карты он быть не может.
    let reach = (near.isqrt() + 1).min(side);
    let mut pairs = Vec::new();
    for a in 0..population {
        let mut rng = Rng::new(u64::from(config.seed), 0, a as u32, Purpose::Neighbours);
        let (x, y) = map_position(a, population);
        for row in y..=(y + reach).min(side - 1) {
            for column in x.saturating_sub(reach)..=(x + reach).min(side - 1) {
                let b = row * side + column;
                // Каждую пару рассматриваем один раз.
                if b > a && b < population {
                    pairs.push((distance2(a, b, population), rng.next_u64(), a, b));
                }
            }
        }
    }
    pairs.sort_unstable();
    for (_, _, a, b) in pairs {
        if friends[a].len() < near && friends[b].len() < near {
            befriend(friends, a, b);
        }
    }
}

/// Каждому – несколько случайных знакомых не ближе четверти карты. В крошечном мире их может не найтись.
fn meet_far_away(friends: &mut [Vec<u32>], config: &WorldConfig) {
    let population = friends.len();
    let mut looking: Vec<usize> =
        (0..population).flat_map(|bot| std::iter::repeat_n(bot, config.social.far as usize)).collect();
    for round in 0..FAR_ROUNDS {
        let mut rng = Rng::new(u64::from(config.seed), 0, round, Purpose::FarFriends);
        for i in (1..looking.len()).rev() {
            looking.swap(i, rng.below(i + 1));
        }
        let mut unlucky = Vec::new();
        for pair in looking.chunks(2) {
            match *pair {
                [a, b] if a != b && !friends[a].contains(&(b as u32)) && !live_nearby(a, b, population) => {
                    befriend(friends, a, b);
                }
                _ => unlucky.extend_from_slice(pair),
            }
        }
        looking = unlucky;
    }
}

fn befriend(friends: &mut [Vec<u32>], a: usize, b: usize) {
    friends[a].push(b as u32);
    friends[b].push(a as u32);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::default_config;

    fn circles(population: u32) -> Vec<Vec<u32>> {
        acquaint(&WorldConfig { population, ..default_config() })
    }

    #[test]
    fn friendships_are_mutual() {
        for population in [1, 2, 7, 40, 1000, 1001] {
            let friends = circles(population);
            for (bot, own) in friends.iter().enumerate() {
                assert!(!own.contains(&(bot as u32)));
                assert!(own.windows(2).all(|pair| pair[0] < pair[1]), "без повторов");
                assert!(own.iter().all(|&friend| friends[friend as usize].contains(&(bot as u32))));
            }
        }
    }

    #[test]
    fn most_friends_live_nearby_and_two_live_far() {
        let friends = circles(1000);
        let config = default_config().social;
        let total: usize = friends.iter().map(Vec::len).sum();
        let expected = (config.near + config.far) as usize * 1000;
        assert!(total <= expected && total as f64 > 0.98 * expected as f64, "{total}");
        let mut far = 0;
        for (bot, own) in friends.iter().enumerate() {
            let distances = own.iter().map(|&friend| distance2(bot, friend as usize, 1000));
            let near = distances.filter(|&distance| distance <= 32).count();
            assert!(near <= config.near as usize && near >= 6, "бот {bot}: {near}");
            far += own.iter().filter(|&&friend| !live_nearby(bot, friend as usize, 1000)).count();
        }
        assert!(far as f64 > 0.98 * 2000.0, "{far}");
    }

    #[test]
    fn circles_depend_on_seed_and_settings() {
        let config = default_config();
        assert_eq!(acquaint(&config), acquaint(&config));
        assert_ne!(acquaint(&config), acquaint(&WorldConfig { seed: 2, ..config.clone() }));
        let mut alone = config;
        (alone.social.near, alone.social.far) = (0, 0);
        assert!(acquaint(&alone).iter().all(Vec::is_empty));
    }

    #[test]
    fn map_is_a_square() {
        assert_eq!(map_side(1000), 32);
        assert_eq!(map_side(1024), 32);
        assert_eq!(map_position(33, 1000), (1, 1));
    }
}
