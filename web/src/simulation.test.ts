import { readFileSync } from "node:fs";
import { beforeAll, expect, test } from "vitest";
import { initSync, Simulation } from "./wasm/economy_wasm.js";

const read = (path: string) => readFileSync(new URL(path, import.meta.url));
const config = read("../../configs/default.toml").toString();

beforeAll(() => {
  initSync({ module: read("./wasm/economy_wasm_bg.wasm") });
});

test("браузерная сборка даёт тот же мир, что и консоль", () => {
  const simulation = new Simulation(config);
  simulation.step(360);
  const golden = read("../../crates/core/tests/golden.txt").toString().trim();
  expect(simulation.fingerprint()).toBe(golden);
});

test("развилка не зависит от исходного мира", () => {
  const original = new Simulation(config);
  const fork = original.fork();
  original.step(10);
  expect(fork.day).toBe(0);
  fork.step(10);
  expect(fork.fingerprint()).toBe(original.fingerprint());
});

test("ошибка в настройках доходит до интерфейса", () => {
  expect(() => new Simulation("seed = 1")).toThrow("ошибка в настройках");
});
