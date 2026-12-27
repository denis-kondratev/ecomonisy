use economy_core::{DAYS_PER_YEAR, Good, World, WorldConfig};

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

/// Копируем посреди месяца, когда часть ботов уже учится новой профессии.
#[test]
fn fork_and_saved_state_continue_identically() {
    for seed in 1..4 {
        let config = WorldConfig { seed, ..default_world().config().clone() };
        let mut original = World::new(config).unwrap();
        live(&mut original, 100);
        let trainees: u32 = original.stats().goods.iter().map(|good| good.trainees).sum();
        assert!(trainees > 0);
        let mut fork = original.clone();
        let mut restored: World = serde_json::from_str(&serde_json::to_string(&original).unwrap()).unwrap();
        for world in [&mut original, &mut fork, &mut restored] {
            live(world, 100);
        }
        assert_eq!(original.fingerprint(), fork.fingerprint());
        assert_eq!(original.fingerprint(), restored.fingerprint());
        assert_eq!(original.stats(), restored.stats());
    }
}

/// То же, когда в мире уже есть фирмы, вакансии и работники. Чтобы не ждать годы, фирмы открывают охотнее.
#[test]
fn world_with_firms_is_saved_whole() {
    let mut config = default_world().config().clone();
    config.firms.open_chance = 1.0;
    (config.firms.risk, config.goods.food.initial_share, config.goods.clothes.initial_share) =
        (1.0, 0.7, 0.3);
    let mut original = World::new(config).unwrap();
    live(&mut original, 400);
    let firms = original.stats().firms.unwrap();
    assert!(firms.hired > 0, "{firms:?}");
    let mut restored: World = serde_json::from_str(&serde_json::to_string(&original).unwrap()).unwrap();
    live(&mut original, 60);
    live(&mut restored, 60);
    assert_eq!(original.fingerprint(), restored.fingerprint());
    assert_eq!(original.stats(), restored.stats());
}

/// Тот же файл проверяет `web/src/simulation.test.ts`: консоль и браузер обязаны совпасть.
/// Меняется вместе с правилами: `UPDATE_GOLDEN=1 cargo test`.
#[test]
fn matches_golden_fingerprint() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden.txt");
    let mut world = default_world();
    // Третий год нужен, чтобы захватить телефоны.
    live(&mut world, 3 * DAYS_PER_YEAR);
    let actual = format!("{:016x}", world.fingerprint());
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::write(path, format!("{actual}\n")).unwrap();
    }
    assert_eq!(actual, std::fs::read_to_string(path).unwrap().trim());
}

/// Отпечаток денег, профессий, складов и цен по указанным товарам за `months` месяцев. Новые поля мира он не видит,
/// поэтому годится для сравнения с миром прошлых этапов.
fn history_hash(config: WorldConfig, goods: &[Good], months: u32) -> String {
    let mut world = World::new(config).unwrap();
    let mut hash = 0xCBF2_9CE4_8422_2325u64;
    let mut add = |value: u64| hash = (hash ^ value).wrapping_mul(0x0000_0100_0000_01B3);
    for _ in 0..months {
        live(&mut world, 30);
        for (bot, &money) in world.bot_money().iter().enumerate() {
            add(money as u64);
            add(world.bot_professions()[bot] as u64);
            for &good in goods {
                add(world.goods().own(good, bot) as u64);
                add(world.goods().shop(good, bot) as u64);
            }
        }
        goods.iter().for_each(|&good| add(world.market_price(good).to_bits()));
    }
    format!("{hash:016x}")
}

/// Третий год нужен, чтобы захватить и появление новинок.
const WITH_PHONES: u32 = 30;

/// Прежняя минимальная единица, в 1000 раз крупнее нынешней: с ней считали миры до этапа 2в.1.
fn with_old_money(mut config: WorldConfig) -> WorldConfig {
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
    config
}

/// Товары, которые были в мире до этапа 2д.1.
const BEFORE_HOMES: [Good; 5] = [Good::Food, Good::Clothes, Good::Tools, Good::Shows, Good::Phones];

/// Товары, которые были в мире на этапе 2д.1.
const WITH_HOMES: [Good; 7] =
    [Good::Food, Good::Clothes, Good::Tools, Good::Shows, Good::Phones, Good::Housing, Good::Furniture];

/// Все товары этапа 2д.2.
const WITH_CARE: [Good; 9] = [
    Good::Food,
    Good::Clothes,
    Good::Tools,
    Good::Shows,
    Good::Phones,
    Good::Housing,
    Good::Furniture,
    Good::Medicine,
    Good::Lessons,
];

/// Мир этапа 3а.1, шесть лет. Файл снят с ядра этапа 3а.1 и больше не обновляется.
#[test]
fn stage_three_a_one_world_is_unchanged() {
    assert_eq!(history_hash(stage_three_a_one(), &WITH_CARE, 72), include_str!("stage-3a1.txt").trim());
}

/// Настройки этапа 3а.1.
fn stage_three_a_one() -> WorldConfig {
    let mut config = default_world().config().clone();
    config.switches.division = false;
    config
}

/// Мир этапа 3а, шесть лет. Файл снят с ядра этапа 3а и больше не обновляется.
#[test]
fn stage_three_a_world_is_unchanged() {
    assert_eq!(history_hash(stage_three_a(), &WITH_CARE, 72), include_str!("stage-3a.txt").trim());
}

/// Настройки этапа 3а.
fn stage_three_a() -> WorldConfig {
    let mut config = stage_three_a_one();
    config.switches.firm_reach = false;
    config
}

/// Мир этапа 2г, шесть лет. Файл снят с ядра этапа 2г и больше не обновляется.
#[test]
fn stage_two_g_world_is_unchanged() {
    assert_eq!(history_hash(stage_two_g(), &WITH_CARE, 72), include_str!("stage-2g.txt").trim());
}

/// Настройки этапа 2г.
fn stage_two_g() -> WorldConfig {
    let mut config = stage_three_a();
    config.switches.firms = false;
    config
}

/// Мир с сёлами и первыми торговцами, которые продают по местной цене и никому в чужом селе не известны, шесть лет.
/// Файл снят с ядра до правил `trader_discount` и `trader_fame` и больше не обновляется.
#[test]
fn world_of_first_traders_is_unchanged() {
    assert_eq!(history_hash(first_traders(), &WITH_CARE, 72), include_str!("stage-2g-first.txt").trim());
}

/// Сёла без правил цены и заметности торговца.
fn first_traders() -> WorldConfig {
    let mut config = stage_two_g();
    (config.switches.trader_discount, config.switches.trader_fame) = (false, false);
    config
}

/// Мир этапа 2д.2, шесть лет. Файл снят с ядра этапа 2д.2 и больше не обновляется.
#[test]
fn stage_two_d_two_world_is_unchanged() {
    assert_eq!(history_hash(stage_two_d_two(), &WITH_CARE, 72), include_str!("stage-2d2.txt").trim());
}

/// Настройки этапа 2д.2.
fn stage_two_d_two() -> WorldConfig {
    let mut config = stage_two_g();
    config.furniture.plenty_power = 1.0;
    let switches = &mut config.switches;
    (switches.distance, switches.land, switches.traders) = (false, false, false);
    config
}

/// Мир этапа 2д.1, шесть лет. Файл снят с ядра этапа 2д.1 и больше не обновляется.
#[test]
fn stage_two_d_one_world_is_unchanged() {
    assert_eq!(history_hash(stage_two_d_one(), &WITH_HOMES, 72), include_str!("stage-2d1.txt").trim());
}

/// Настройки этапа 2д.1.
fn stage_two_d_one() -> WorldConfig {
    let mut config = stage_two_d_two();
    let switches = &mut config.switches;
    (switches.furniture_plenty, switches.medicine, switches.lessons) = (false, false, false);
    (switches.reserve, switches.ceiling) = (false, false);
    config
}

/// Мир этапа 2в.1, шесть лет. Файл снят с ядра этапа 2в.1 и больше не обновляется.
#[test]
fn stage_two_c_one_world_is_unchanged() {
    assert_eq!(history_hash(stage_two_c_one(), &BEFORE_HOMES, 72), include_str!("stage-2c1.txt").trim());
}

/// Настройки этапа 2в.1.
fn stage_two_c_one() -> WorldConfig {
    let mut config = stage_two_d_one();
    config.switches.leftover_floor = false;
    config.switches.housing = false;
    config.switches.furniture = false;
    config
}

/// Мир этапа 2в, шесть лет. Файл снят с ядра этапа 2в и больше не обновляется.
#[test]
fn stage_two_c_world_is_unchanged() {
    assert_eq!(history_hash(stage_two_c(), &BEFORE_HOMES, 72), include_str!("stage-2c.txt").trim());
}

/// Настройки этапа 2в: прежняя денежная единица, гардероб не обновляют, шаг пробы вдвое мельче.
fn stage_two_c() -> WorldConfig {
    let mut config = with_old_money(stage_two_c_one());
    config.switches.renewal = false;
    config.switches.need_floor = false;
    config.quality.step = 0.25;
    config
}

/// Настройки этапа 2б: без качества, концертов и исправления голода.
fn stage_two_b() -> WorldConfig {
    let mut config = stage_two_c();
    config.switches.stale_review = false;
    config.switches.quality = false;
    config.switches.concerts = false;
    config
}

/// Мир этапа 2б. Шесть лет, чтобы захватить и первые поломки телефонов, и машины у многих мастеров.
/// Файл снят с ядра этапа 2б и больше не обновляется.
#[test]
fn stage_two_b_world_is_unchanged() {
    assert_eq!(history_hash(stage_two_b(), &BEFORE_HOMES, 72), include_str!("stage-2b.txt").trim());
}

fn without_growth() -> WorldConfig {
    let mut config = stage_two_b();
    config.switches.skill = false;
    config.switches.machines = false;
    config.switches.reach = false;
    config
}

/// Мир этапа 2а: без развития мастера в нём не меняется ни одна монета и ни один товар.
/// Файл снят с ядра этапа 2а и больше не обновляется.
#[test]
fn stage_two_a_world_is_unchanged() {
    assert_eq!(
        history_hash(without_growth(), &BEFORE_HOMES, WITH_PHONES),
        include_str!("stage-2a.txt").trim()
    );
}

/// Мир этапа 1: выключенные новинки не должны менять в нём ни одной монеты и ни одного товара.
/// Файл снят с ядра этапа 1 и больше не обновляется.
#[test]
fn stage_one_world_is_unchanged() {
    let mut config = without_growth();
    config.switches.entertainment = false;
    config.switches.phones = false;
    config.switches.standing_out = false;
    config.switches.envy = false;
    config.switches.caution = false;
    config.switches.news = false;
    config.switches.hunger_budget_for_food = false;
    config.switches.ruined_leave = false;
    config.switches.living_reserve = false;
    let hash = history_hash(config, &[Good::Food, Good::Clothes, Good::Tools], WITH_PHONES);
    assert_eq!(hash, include_str!("stage-1.txt").trim());
}

#[test]
fn bad_configs_are_rejected() {
    let good = include_str!("../../../configs/default.toml");
    assert!(WorldConfig::from_toml(&good.replace("population", "popluation")).is_err());
    assert!(WorldConfig::from_toml(&good.replace("population = 1000", "population = 0")).is_err());
    assert!(WorldConfig::from_toml(&good.replace("mean = ", "mean = -")).is_err());
    assert!(WorldConfig::from_toml(&good.replace("mean = 1.0", "mean = nan")).is_err());
    assert!(WorldConfig::from_toml(&good.replace("initial_share = 1.0", "initial_share = 0.9")).is_err());
}

#[test]
fn recipes_with_inputs_are_rejected_for_now() {
    let good = include_str!("../../../configs/default.toml");
    let text = good.replacen("inputs = []", "inputs = [{ good = \"clothes\", amount = 0.5 }]", 2);
    let error = WorldConfig::from_toml(&text).unwrap_err().to_string();
    assert!(error.contains("goods.food.inputs"), "{error}");
}

#[test]
fn professions_and_talents_follow_config() {
    let mut config = default_world().config().clone();
    config.goods.food.initial_share = 0.5;
    config.goods.clothes.initial_share = 0.3;
    config.goods.tools.initial_share = 0.2;
    let world = World::new(config).unwrap();
    for profession in Good::ALL {
        let count = world.bot_professions().iter().filter(|&&p| p == profession).count();
        let expected = world.config().goods.get(profession).initial_share * 1000.0;
        assert!((count as f64 - expected).abs() < 60.0, "{profession:?}: {count}, ожидалось {expected}");

        let talents = world.bot_talents(profession);
        let mean = talents.iter().sum::<f64>() / talents.len() as f64;
        assert!((mean - 1.0).abs() < 0.03, "средний талант {mean}");
        assert!(talents.iter().all(|&t| t >= world.config().talent.min));
    }
    assert_ne!(world.bot_talents(Good::Food), world.bot_talents(Good::Tools));
}
