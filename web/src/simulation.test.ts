import { readFileSync } from "node:fs";
import { beforeAll, expect, test } from "vitest";
import {
  advance,
  DAYS_PER_MONTH,
  PHONES,
  readStats,
  type Stats,
  summarizeGroups,
  traineeCount,
} from "./economy";
import { formatDate, formatMonth } from "./format";
import { VIEWS } from "./views";
import { initSync, Simulation } from "./wasm/economy_wasm.js";

const read = (path: string) => readFileSync(new URL(path, import.meta.url));
const config = read("../../configs/default.toml").toString();

beforeAll(() => {
  initSync({ module: read("./wasm/economy_wasm_bg.wasm") });
});

test("браузерная сборка даёт тот же мир, что и консоль", () => {
  const simulation = new Simulation(config);
  simulation.step(1080);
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

test("показатели переведены в монеты и сходятся с ядром", () => {
  const simulation = new Simulation(config);
  const core = JSON.parse(simulation.statsJson());
  const start = readStats(simulation);
  expect(start.money).toBe(core.money_supply / 100);
  // Цена первого дня – из настроек: 250 минимальных единиц.
  expect(start.goods[0]?.price).toBe(core.goods[0].price / 100);
  for (const groups of Object.values(start.traits)) {
    const bots = groups.reduce((sum, group) => sum + group.bots, 0);
    const money = groups.reduce((sum, group) => sum + group.money * group.bots, 0);
    expect(bots).toBe(simulation.botProfessions().length);
    expect(money).toBeCloseTo(start.money, 3);
  }
  // На старте все фермеры просят одну цену, а одежду ещё никто не делает.
  expect(start.goods[0]?.asked).toEqual({ low: 2.5, median: 2.5, high: 2.5 });
  expect(start.goods[1]?.asked).toBeNull();
});

test("профессии и ученики у ботов те же, что в показателях", () => {
  const simulation = new Simulation(config);
  let seen = 0;
  for (let month = 0; month < 6; month++) {
    simulation.step(DAYS_PER_MONTH);
    const stats = readStats(simulation);
    const training = simulation.botTraining();
    const professions = simulation.botProfessions();
    stats.goods.forEach(({ workers, trainees }, good) => {
      const bots = [...professions.keys()].filter((bot) => professions[bot] === good);
      expect(bots.filter((bot) => training[bot]).length).toBe(trainees);
      expect(bots.filter((bot) => !training[bot]).length).toBe(workers);
    });
    seen += traineeCount(stats);
  }
  expect(seen).toBeGreaterThan(0);
});

test("месяц записывается в последний день, скорость не влияет на показатели", () => {
  const run = (chunk: number) => {
    const simulation = new Simulation(config);
    const months: Stats[] = [];
    while (simulation.day < 90) {
      advance(simulation, Math.min(chunk, 90 - simulation.day), 1e9, (stats) => months.push(stats));
    }
    return months;
  };
  const months = run(1);
  expect(months.map(({ day }) => day)).toEqual([30, 60, 90]);
  expect(run(47)).toEqual(months);
});

test("телефоны на карте и в показателях – одни и те же, а до 3-го года их нет", () => {
  const simulation = new Simulation(config);
  simulation.step(720);
  expect(readStats(simulation).phoneShare).toBeNull();
  expect(readStats(simulation).goods[PHONES]?.price).toBeNull();
  simulation.step(180);
  const stats = readStats(simulation);
  const kinds = VIEWS.phones.read(simulation);
  const owners = kinds.filter((kind) => kind === 2).length;
  const known = kinds.filter((kind) => kind > 0).length;
  expect(owners).toBeGreaterThan(0);
  expect(stats.phoneShare).toBe(owners / 1000);
  expect(known).toBeGreaterThan(owners);
  expect(known).toBeLessThan(1000);
  expect(stats.phoneKnownShare).toBe(known / 1000);
  for (const groups of Object.values(stats.traits)) {
    expect(groups.reduce((sum, group) => sum + group.phoneOwners, 0)).toBe(owners);
  }
});

test("без запаса времени проживается ровно один день", () => {
  const simulation = new Simulation(config);
  expect(advance(simulation, 100, 0, () => {})).toBe(1);
  expect(simulation.day).toBe(1);
});

test("группы сводятся за последний год по своей черте, а переходы – за всё время", () => {
  const groups = (income: number, money: number) =>
    Array.from({ length: 5 }, () => ({
      bots: 200,
      money,
      income,
      satisfaction: 0.5,
      phoneOwners: 50,
      careerChanges: 1,
    }));
  const month = (day: number, income: number): Stats => ({
    day,
    money: 0,
    gini: 0,
    top10Share: 0,
    hungryShare: 0,
    phoneShare: 0.25,
    phoneKnownShare: 0.5,
    goods: [],
    traits: {
      resolve: groups(income, day),
      ambition: groups(2 * income, day),
      envy: groups(0, day),
    },
  });
  const months = Array.from({ length: 24 }, (_, i) => month((i + 1) * 30, i < 12 ? 100 : 7));
  expect(summarizeGroups(months, "ambition")[4]?.income).toBe(14);
  expect(summarizeGroups(months, "resolve")[4]).toEqual({
    bots: 200,
    income: 7,
    money: 720,
    satisfaction: 0.5,
    phoneShare: 0.25,
    changesPer100: 12,
  });
});

test("дата считается с первого дня первого года", () => {
  expect(formatDate(1)).toBe("Год 1, месяц 1, день 1");
  expect(formatDate(360)).toBe("Год 1, месяц 12, день 30");
  expect(formatDate(361)).toBe("Год 2, месяц 1, день 1");
  expect(formatMonth(390)).toBe("Год 2, месяц 1");
});
