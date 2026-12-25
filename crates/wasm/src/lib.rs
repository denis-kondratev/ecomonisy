//! Тонкий мост в браузер. Правил экономики здесь быть не должно.

use economy_core::{World, WorldConfig};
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

    /// Деньги ботов для отрисовки. `f64` точен до 2^53 минимальных единиц.
    #[wasm_bindgen(js_name = botMoney)]
    pub fn bot_money(&self) -> Vec<f64> {
        self.world.bot_money().into_iter().map(|m| m as f64).collect()
    }

    #[wasm_bindgen(getter, js_name = moneySupply)]
    pub fn money_supply(&self) -> f64 {
        self.world.stats().money_supply as f64
    }

    #[wasm_bindgen(getter, js_name = moneyGini)]
    pub fn money_gini(&self) -> f64 {
        self.world.stats().money_gini
    }

    pub fn fingerprint(&self) -> String {
        format!("{:016x}", self.world.fingerprint())
    }
}
