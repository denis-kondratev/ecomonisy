//! Тонкий мост в браузер. Правил экономики здесь быть не должно.

use economy_core::{Good, World, WorldConfig};
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub struct Simulation {
    world: World,
}

#[wasm_bindgen]
impl Simulation {
    #[wasm_bindgen(constructor)]
    pub fn new(config_toml: &str) -> Result<Simulation, JsError> {
        let world = World::new(WorldConfig::from_toml(config_toml)?)?;
        Ok(Self { world })
    }

    pub fn step(&mut self, days: u32) -> Result<(), JsError> {
        for _ in 0..days {
            self.world.step()?;
        }
        Ok(())
    }

    /// Независимая копия мира для «Развилки».
    pub fn fork(&self) -> Simulation {
        Self { world: self.world.clone() }
    }

    #[wasm_bindgen(getter)]
    pub fn day(&self) -> u32 {
        self.world.day()
    }

    /// Показатели мира (`Stats`) в JSON. Потоки – с начала месяца, деньги – в минимальных единицах.
    #[wasm_bindgen(js_name = statsJson)]
    pub fn stats_json(&self) -> Result<String, JsError> {
        Ok(serde_json::to_string(&self.world.stats())?)
    }

    /// Номер профессии каждого бота в порядке `Good::ALL`.
    #[wasm_bindgen(js_name = botProfessions)]
    pub fn bot_professions(&self) -> Vec<u8> {
        self.world.bot_professions().iter().map(|&good| good as u8).collect()
    }

    /// 1 – бот учится новой профессии, 0 – работает.
    #[wasm_bindgen(js_name = botTraining)]
    pub fn bot_training(&self) -> Vec<u8> {
        (0..self.world.bot_professions().len()).map(|bot| u8::from(self.world.is_training(bot))).collect()
    }

    /// На кого бот работает: номер владельца фирмы, у самого владельца – его собственный. -1 – бот работает на
    /// себя, -2 – ищет работу.
    #[wasm_bindgen(js_name = botFirms)]
    pub fn bot_firms(&self) -> Vec<i32> {
        let firm = |bot| match self.world.employer(bot) {
            Some(owner) => owner as i32,
            None if self.world.is_jobless(bot) => -2,
            None if self.world.firm_view(bot).is_some() => bot as i32,
            None => -1,
        };
        (0..self.world.bot_professions().len()).map(firm).collect()
    }

    /// 0 – бот не знает о телефоне, 1 – знает, но его нет, 2 – есть работающий телефон.
    #[wasm_bindgen(js_name = botPhones)]
    pub fn bot_phones(&self) -> Vec<u8> {
        let kind = |bot| match (self.world.has_phone(bot), self.world.knows_phone(bot)) {
            (true, _) => 2,
            (false, true) => 1,
            (false, false) => 0,
        };
        (0..self.world.bot_professions().len()).map(kind).collect()
    }

    /// Качество работающего телефона каждого бота в десятых долях, 0 – телефона нет.
    #[wasm_bindgen(js_name = botPhoneQuality)]
    pub fn bot_phone_quality(&self) -> Vec<u8> {
        let tenths = |bot| (self.world.bot(bot).phone_quality * 10.0).round() as u8;
        (0..self.world.bot_professions().len()).map(tenths).collect()
    }

    /// Опыт каждого бота в его нынешней профессии, в процентах от 0 до 100.
    #[wasm_bindgen(js_name = botSkills)]
    pub fn bot_skills(&self) -> Vec<u8> {
        let percent = |bot| (self.world.bot(bot).skill * 100.0) as u8;
        (0..self.world.bot_professions().len()).map(percent).collect()
    }

    /// Размер дома каждого бота в процентах от обычного.
    #[wasm_bindgen(js_name = botHomes)]
    pub fn bot_homes(&self) -> Vec<f32> {
        let usual = self.world.config().housing.usual_size;
        let percent = |bot| (self.world.bot(bot).home / usual * 100.0) as f32;
        (0..self.world.bot_professions().len()).map(percent).collect()
    }

    /// Уровень жизни каждого бота: сколько потребностей у него закрыто.
    #[wasm_bindgen(js_name = botLevels)]
    pub fn bot_levels(&self) -> Vec<f32> {
        (0..self.world.bot_professions().len()).map(|bot| self.world.bot(bot).level as f32).collect()
    }

    /// Родное село каждого бота.
    #[wasm_bindgen(js_name = botVillages)]
    pub fn bot_villages(&self) -> Vec<u8> {
        (0..self.world.bot_professions().len()).map(|bot| self.world.home_village(bot) as u8).collect()
    }

    /// Почём в каждом селе вещь качества 1, в минимальных единицах. 0 – там её давно не продавали.
    #[wasm_bindgen(js_name = villagePrices)]
    pub fn village_prices(&self, good: usize) -> Vec<f64> {
        let Some(&good) = Good::ALL.get(good) else {
            return Vec::new();
        };
        let price = |village| self.world.village_price(good, village).unwrap_or(0.0);
        (0..self.world.village_count()).map(price).collect()
    }

    /// Всё, что видно об одном боте (`BotView`), в JSON. Деньги – в минимальных единицах.
    #[wasm_bindgen(js_name = botJson)]
    pub fn bot_json(&self, bot: usize) -> Result<String, JsError> {
        if bot >= self.world.bot_professions().len() {
            return Err(JsError::new(&format!("нет бота с номером {bot}")));
        }
        Ok(serde_json::to_string(&self.world.bot(bot))?)
    }

    pub fn fingerprint(&self) -> String {
        format!("{:016x}", self.world.fingerprint())
    }
}
