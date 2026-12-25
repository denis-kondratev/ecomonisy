use economy_core::{DAYS_PER_YEAR, World, WorldConfig};

fn default_world() -> World {
    let config = WorldConfig::from_toml(include_str!("../../../configs/default.toml")).unwrap();
    World::new(config).unwrap()
}

fn live(world: &mut World, days: u32) {
    for _ in 0..days {
        world.step().unwrap();
    }
}

#[test]
fn same_config_gives_same_world() {
    let (mut a, mut b) = (default_world(), default_world());
    live(&mut a, DAYS_PER_YEAR);
    live(&mut b, DAYS_PER_YEAR);
    assert_eq!(a.fingerprint(), b.fingerprint());
}

#[test]
fn seed_changes_world() {
    let mut config = default_world().config().clone();
    config.seed += 1;
    assert_ne!(World::new(config).unwrap().fingerprint(), default_world().fingerprint());
}

#[test]
fn fork_and_saved_state_continue_identically() {
    let mut original = default_world();
    live(&mut original, 10);
    let mut fork = original.clone();
    let mut restored: World = serde_json::from_str(&serde_json::to_string(&original).unwrap()).unwrap();
    for world in [&mut original, &mut fork, &mut restored] {
        live(world, 50);
    }
    assert_eq!(original.fingerprint(), fork.fingerprint());
    assert_eq!(original.fingerprint(), restored.fingerprint());
}

/// Тот же файл проверяет `web/src/simulation.test.ts`: консоль и браузер обязаны совпасть.
/// Меняется вместе с правилами: `UPDATE_GOLDEN=1 cargo test`.
#[test]
fn matches_golden_fingerprint() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.txt");
    let mut world = default_world();
    live(&mut world, DAYS_PER_YEAR);
    let actual = format!("{:016x}", world.fingerprint());
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, format!("{actual}\n")).unwrap();
    }
    assert_eq!(actual, std::fs::read_to_string(path).unwrap().trim());
}

#[test]
fn bad_configs_are_rejected() {
    let good = include_str!("../../../configs/default.toml");
    assert!(WorldConfig::from_toml(&good.replace("population", "popluation")).is_err());
    assert!(WorldConfig::from_toml(&good.replace("population = 1000", "population = 0")).is_err());
    assert!(WorldConfig::from_toml(&good.replace("mean = ", "mean = -")).is_err());
}
