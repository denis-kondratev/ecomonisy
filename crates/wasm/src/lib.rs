//! Тонкий мост в браузер. Правил экономики здесь быть не должно.

use economy_core::{World, WorldConfig};
use serde::Deserialize;
use wasm_bindgen::prelude::*;

/// Дни учёбы не видны снаружи ядра, поэтому читаются из сохранённого состояния мира.
#[derive(Deserialize)]
struct SavedWorld {
    bots: SavedBots,
}

#[derive(Deserialize)]
struct SavedBots {
    training_left: Vec<u32>,
}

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
    pub fn bot_training(&self) -> Result<Vec<u8>, JsError> {
        let saved: SavedWorld = serde_json::from_slice(&serde_json::to_vec(&self.world)?)?;
        Ok(saved.bots.training_left.iter().map(|&days| u8::from(days > 0)).collect())
    }

    pub fn fingerprint(&self) -> String {
        format!("{:016x}", self.world.fingerprint())
    }
}
