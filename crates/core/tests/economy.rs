//! Поведение мира целиком на нескольких seed.

use economy_core::{DAYS_PER_YEAR, Good, GoodsError, SimError, World, WorldConfig};

const SEEDS: std::ops::Range<u32> = 1..6;

fn world(seed: u32) -> World {
    let mut config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
    config.seed = seed;
    World::new(config).unwrap()
}

/// Деньги и товары сверяет сам `step`, здесь важно, что прогон не останавливается.
#[test]
fn nobody_goes_negative() {
    for seed in SEEDS {
        let mut world = world(seed);
        let supply = world.stats().money_supply;
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
            assert!(world.bot_money().iter().all(|&money| money >= 0), "seed {seed}, день {}", world.day());
        }
        assert_eq!(world.stats().money_supply, supply);
    }
}

/// Крайние, но допустимые настройки не должны ронять программу паникой.
#[test]
fn extreme_output_is_an_error_not_a_panic() {
    let mut config = world(1).config().clone();
    config.population = 50;
    config.initial_goods.tools = 1e6;
    config.production.capital_exponent = 0.99;
    config.production.max_stock_days = 3600.0;
    config.talent.mean = 100.0;
    for good in [&mut config.goods.food, &mut config.goods.clothes, &mut config.goods.tools] {
        good.output = 1e6;
    }
    let mut world = World::new(config).unwrap();
    let error = (0..60).find_map(|_| world.step().err());
    assert!(matches!(error, Some(SimError::Goods(GoodsError::Overflow(_)))), "{error:?}");
}

/// Бот не может потратить больше, чем имеет, как бы велики ни были доли.
#[test]
fn largest_spending_shares_do_not_stop_the_world() {
    let mut config = world(1).config().clone();
    config.market.daily_share = 1.0;
    config.market.hungry_share = 1.0;
    config.market.saving_share = 1.0;
    config.market.tools_share = 1.0;
    let mut world = World::new(config).unwrap();
    for _ in 0..DAYS_PER_YEAR {
        world.step().unwrap();
    }
}

/// Если бы первые по списку имели преимущество, деньги коррелировали бы с номером бота. Мир здесь – один рынок:
/// в мире с сёлами номер – это ещё и место на карте, а там земля разная.
#[test]
fn bot_index_gives_no_advantage() {
    let mut total = 0.0;
    for seed in SEEDS {
        let mut config = world(seed).config().clone();
        let switches = &mut config.switches;
        (switches.distance, switches.land, switches.traders) = (false, false, false);
        let mut world = World::new(config).unwrap();
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
        }
        total += index_correlation(&world.bot_money());
    }
    // У 5 миров по 1000 ботов случайное отклонение среднего – около 0,014.
    let mean = total / SEEDS.len() as f64;
    assert!(mean.abs() < 0.05, "корреляция номера и денег {mean}");
}

/// Цены складываются сами: неурожай делает еду дороже, изобилие – дешевле.
#[test]
fn food_price_follows_scarcity() {
    let price = |seed: u32, output_factor: f64| {
        let mut config = world(seed).config().clone();
        config.goods.food.output *= output_factor;
        // Фермеры сыты и так, поэтому рынку еды нужны и другие профессии.
        config.goods.food.initial_share = 0.4;
        config.goods.clothes.initial_share = 0.6;
        let mut world = World::new(config).unwrap();
        for _ in 0..60 {
            world.step().unwrap();
        }
        world.market_price(Good::Food)
    };
    for seed in SEEDS {
        let (scarce, normal, abundant) = (price(seed, 0.5), price(seed, 1.0), price(seed, 2.0));
        assert!(scarce > normal && normal > abundant, "seed {seed}: {scarce} {normal} {abundant}");
    }
}

/// На старте все фермеры. Остальные профессии появляются только потому, что кто-то решился уйти.
#[test]
fn professions_emerge_from_an_all_farmer_start() {
    for seed in SEEDS {
        let mut world = world(seed);
        assert!(world.bot_professions().iter().all(|&profession| profession == Good::Food));
        let mut without_change = world.config().clone();
        without_change.switches.career_change = false;
        let mut without_change = World::new(without_change).unwrap();
        for _ in 0..DAYS_PER_YEAR {
            world.step().unwrap();
            without_change.step().unwrap();
        }
        let workers = world.workers();
        assert!(
            // Когда рынки сёл раздельные, мастера инструментов за первый год находят не все сёла.
            workers[..2].iter().all(|&count| count > 50)
                && workers[2] > 20
                && workers[3] > 0
                && workers[4] == 0,
            "seed {seed}: {workers:?}"
        );
        assert!(world.stats().goods[..4].iter().all(|good| good.sales > 0.0));
        assert_eq!(without_change.workers(), [1000, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
}

fn index_correlation(values: &[i64]) -> f64 {
    let n = values.len() as f64;
    let mean_index = (n - 1.0) / 2.0;
    let mean = values.iter().sum::<i64>() as f64 / n;
    let (mut covariance, mut index_variance, mut variance) = (0.0, 0.0, 0.0);
    for (index, &value) in values.iter().enumerate() {
        let (dx, dy) = (index as f64 - mean_index, value as f64 - mean);
        covariance += dx * dy;
        index_variance += dx * dx;
        variance += dy * dy;
    }
    covariance / (index_variance * variance).sqrt()
}
