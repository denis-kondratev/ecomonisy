import { readFileSync } from "node:fs";
import { beforeAll, expect, test } from "vitest";
import { describeBot } from "./card";
import {
  advance,
  CLOTHES,
  DAYS_PER_MONTH,
  MINOR_UNITS,
  PHONES,
  PROFESSIONS,
  readBot,
  readStats,
  SHOWS,
  type Stats,
  summarizeGroups,
  traineeCount,
} from "./economy";
import { formatDate, formatMonth, price } from "./format";
import { PRICE_VIEWS, VIEWS } from "./views";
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
  expect(start.money).toBe(core.money_supply / MINOR_UNITS);
  // У бота в среднем около 1000 монет, как и до перехода на мелкую единицу.
  expect(start.money / 1000).toBeGreaterThan(950);
  expect(start.money / 1000).toBeLessThan(1050);
  // Цена первого дня – из настроек: 250 000 минимальных единиц.
  expect(start.goods[0]?.price).toBe(core.goods[0].price / MINOR_UNITS);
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
    const [professions, firms] = [simulation.botProfessions(), simulation.botFirms()];
    stats.goods.forEach(({ workers, trainees }, good) => {
      // Безработный помнит прежнее дело, но никого не представляет.
      const bots = [...professions.keys()].filter(
        (bot) => professions[bot] === good && firms[bot] !== -2,
      );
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

test("опыт на карте и в показателях – один и тот же, а машины и залы растут", () => {
  const simulation = new Simulation(config);
  expect(VIEWS.skill.read(simulation).every((kind) => kind === 0)).toBe(true);
  simulation.step(1080);
  const stats = readStats(simulation);
  const [skills, training] = [simulation.botSkills(), simulation.botTraining()];
  const [professions, firms] = [simulation.botProfessions(), simulation.botFirms()];
  stats.goods.forEach(({ skill }, good) => {
    const own = [...skills.keys()].filter(
      (bot) => professions[bot] === good && !training[bot] && firms[bot] !== -2,
    );
    const mean = own.reduce((sum, bot) => sum + (skills[bot] ?? 0), 0) / own.length / 100;
    // Ядро отдаёт целые проценты, отброшена дробная часть.
    expect(skill - mean).toBeGreaterThanOrEqual(0);
    expect(skill - mean).toBeLessThan(0.01);
  });
  const kinds = VIEWS.skill.read(simulation);
  expect(new Set(kinds).size).toBeGreaterThan(2);
  expect(Math.max(...kinds)).toBeLessThan(VIEWS.skill.kinds.length);
  expect(stats.goods.reduce((sum, { machines }) => sum + machines, 0)).toBeGreaterThan(0);
  expect(stats.goods[SHOWS]?.machines).toBe(0);
  // Зал то растёт, то сжимается, поэтому сравниваем с залом новичка, reach.start.
  expect(stats.largestHall).toBeGreaterThan(20);
});

test("качество телефона на карте – у тех же владельцев, а покупки видны по богатству", () => {
  const simulation = new Simulation(config);
  simulation.step(1080);
  const kinds = VIEWS.quality.read(simulation);
  const owners = VIEWS.phones.read(simulation).map((kind) => (kind === 2 ? 1 : 0));
  expect(kinds.map((kind) => (kind > 0 ? 1 : 0))).toEqual(owners);
  expect(Math.max(...kinds)).toBeLessThan(VIEWS.quality.kinds.length);

  const { goods, turnover } = readStats(simulation);
  expect(goods[0]?.quality).toBeNull();
  const clothes = goods[CLOTHES]?.quality;
  expect(clothes?.fifths).toHaveLength(5);
  expect(clothes?.simple.quality).toBeGreaterThanOrEqual(1);
  expect(clothes?.fine.quality).toBeGreaterThan(clothes?.simple.quality ?? 0);
  // Цена – в монетах, как и все цены: рядом со средней, а не в сто раз больше.
  expect(clothes?.simple.price).toBeLessThan(3 * (goods[CLOTHES]?.price ?? 0));
  expect(turnover).toBeGreaterThan(0);
  expect(turnover).toBeLessThan(0.05);
});

test("дома на карте, в карточке и в показателях – одни и те же", () => {
  const simulation = new Simulation(config);
  // На старте у каждого обычный дом и три вещи.
  expect(readStats(simulation).homes).toEqual(Array(5).fill({ size: 1, furniture: 3 }));
  simulation.step(1080);
  const homes = readStats(simulation).homes ?? [];
  const mean = (values: number[]) => values.reduce((sum, value) => sum + value, 0) / values.length;
  const sizes = [...simulation.botHomes()].map((size) => size / 100);
  expect(mean(homes.map(({ size }) => size))).toBeCloseTo(mean(sizes), 4);
  expect(homes[4]?.size).toBeGreaterThan(homes[0]?.size ?? 0);
  const kinds = VIEWS.homes.read(simulation);
  expect(Math.max(...kinds)).toBeLessThan(VIEWS.homes.kinds.length);
  expect(new Set(kinds).size).toBeGreaterThan(1);

  const bots = sizes.map((_, bot) => readBot(simulation, bot));
  expect(mean(bots.map(({ furniture }) => furniture))).toBeCloseTo(
    mean(homes.map(({ furniture }) => furniture)),
    4,
  );
  expect(bots.map(({ home }) => home)).toEqual(sizes);
  const total = bots.reduce((sum, { money, firm }) => sum + money + (firm?.money ?? 0), 0);
  expect(total).toBeCloseTo(readStats(simulation).money, 3);
  const facts = new Map(describeBot(bots[0] as (typeof bots)[number]));
  expect(facts.get("Дом, обычных")).toBe(sizes[0]?.toFixed(2).replace(".", ","));
  expect(facts.has("Мебель")).toBe(true);
  expect(() => simulation.botJson(1000)).toThrow("нет бота");
});

test("уровень, запас и болезни в карточке, на карте и в показателях – одни и те же", () => {
  const simulation = new Simulation(config);
  simulation.step(1080);
  const { life, goods } = readStats(simulation);
  const bots = Array.from({ length: 1000 }, (_, bot) => readBot(simulation, bot));
  const mean = (values: number[]) => values.reduce((sum, value) => sum + value, 0) / values.length;
  for (const key of ["level", "desired", "illness"] as const) {
    expect(mean(life.map((group) => group[key]))).toBeCloseTo(mean(bots.map((bot) => bot[key])), 6);
  }
  // Запас закрыт, когда денег хватает на полгода.
  const reserve = bots.map(({ reserveMonths }) => Math.min((reserveMonths ?? 6) / 6, 1));
  expect(mean(life.map((group) => group.reserve))).toBeCloseTo(mean(reserve), 6);
  expect(bots.every((bot) => bot.desired >= bot.ceiling && bot.level <= 10)).toBe(true);
  const kinds = VIEWS.levels.read(simulation);
  expect(Math.max(...kinds)).toBeLessThan(VIEWS.levels.kinds.length);
  expect(new Set(kinds).size).toBeGreaterThan(2);
  expect(kinds.filter((kind) => kind === 0).length).toBe(
    bots.filter((bot) => bot.level < 4).length,
  );
  // Врачи и учителя есть, и им платят.
  expect(goods).toHaveLength(PROFESSIONS.length);
  expect(goods.slice(7, 9).every(({ workers, price }) => workers > 0 && (price ?? 0) > 0)).toBe(
    true,
  );
  const sick = bots.find((bot) => bot.illness > 0) as (typeof bots)[number];
  expect(new Map(describeBot(sick)).get("Здоровье")).toContain("болеет");
});

test("сёла и повозки на карте, в карточке и в показателях – одни и те же", () => {
  const simulation = new Simulation(config);
  // Пока ничего не продали, цен в сёлах нет.
  expect(PRICE_VIEWS[0]?.view.read(simulation).every((kind) => kind === 0)).toBe(true);
  simulation.step(1080);
  const villages = VIEWS.villages.read(simulation);
  expect(new Set(villages).size).toBe(16);
  const bots = Array.from({ length: 1000 }, (_, bot) => readBot(simulation, bot));
  expect(bots.map(({ homeVillage }) => homeVillage)).toEqual([...villages]);

  const { trade, goods } = readStats(simulation);
  expect(goods[9]?.price).toBeNull();
  expect(trade?.resold).toBeGreaterThan(0);
  expect(trade?.resold).toBeLessThan(0.5);
  expect(trade?.spread[SHOWS]).toBeNull();
  expect(trade?.spread[CLOTHES]).toBeGreaterThan(0);
  expect(trade?.richestVillage).toBeGreaterThan(trade?.poorestVillage ?? 0);
  expect(bots.filter(({ cart }) => cart?.heading != null).length).toBe(trade?.onRoad);

  // Одно село – одна цена. По одежде сёла расходятся.
  const { view } = PRICE_VIEWS[1] as (typeof PRICE_VIEWS)[number];
  const kinds = view.read(simulation);
  const byVillage = new Map([...villages].map((village, bot) => [village, kinds[bot]]));
  expect(kinds.every((kind, bot) => kind === byVillage.get(villages[bot] ?? 0))).toBe(true);
  expect(new Set(kinds).size).toBeGreaterThan(1);
  expect(Math.max(...kinds)).toBeLessThan(view.kinds.length);
});

test("в карточке торговца видно, что он везёт и куда", () => {
  const simulation = new Simulation(config);
  const farmer = readBot(simulation, 0);
  expect(new Map(describeBot(farmer)).has("В повозке")).toBe(false);
  const cart = { cargo: CLOTHES, units: 12, heading: 4, daysLeft: 2 };
  const facts = new Map(describeBot({ ...farmer, profession: 9, cart }));
  expect(facts.get("Дело")).toBe("Торговля");
  expect(facts.get("Где сейчас")).toBe("едет в село 5, осталось дней: 2");
  expect(facts.get("В повозке")).toBe("одежда, 12,0 шт.");
  // Груз настоящего торговца ядро называет так, как ждёт карточка.
  simulation.step(360);
  let loaded: ReturnType<typeof readBot> | undefined;
  for (let day = 0; day < 360 && !loaded; day++) {
    simulation.step(1);
    loaded = [...simulation.botProfessions().keys()]
      .filter((bot) => simulation.botProfessions()[bot] === 9)
      .map((bot) => readBot(simulation, bot))
      .find((bot) => bot.cart && bot.cart.cargo !== null);
  }
  expect(loaded?.cart?.cargo).toBeGreaterThanOrEqual(0);
  expect(loaded?.cart?.units).toBeGreaterThan(0);
});

test("фирмы на карте, в карточке и в показателях – одни и те же", () => {
  // Чтобы не ждать годы, портных с самого начала много, а решаются они сразу.
  const bold = config
    .replace(/^open_chance = .*$/m, "open_chance = 1.0")
    .replace(/^risk = .*$/m, "risk = 1.0")
    .replace(/(\[goods\.food\][\s\S]*?initial_share = )[\d.]+/, "$10.7")
    .replace(/(\[goods\.clothes\][\s\S]*?initial_share = )[\d.]+/, "$10.3");
  const simulation = new Simulation(bold);
  let bots: ReturnType<typeof readBot>[] = [];
  const has = (is: (bot: ReturnType<typeof readBot>) => boolean) => bots.some(is);
  // Ждём день, когда есть и работники, и безработные.
  for (let day = 0; day < 1500; day += 10) {
    simulation.step(10);
    if (!simulation.botFirms().some((firm) => firm === -2)) continue;
    bots = Array.from({ length: 1000 }, (_, bot) => readBot(simulation, bot));
    if (has((bot) => bot.employer !== null)) break;
  }
  const { firms } = readStats(simulation);
  const hired = bots.filter((bot) => bot.employer !== null);
  expect(hired.length).toBeGreaterThan(0);
  expect(firms?.hired).toBe(hired.length);
  expect(bots.reduce((sum, { firm }) => sum + (firm?.workers ?? 0), 0)).toBe(hired.length);

  const names = [...VIEWS.firms.read(simulation)].map((kind) => VIEWS.firms.kinds[kind]?.name);
  const count = (name: string) => names.filter((other) => other === name).length;
  expect(count("Работник, цвет как у владельца")).toBe(hired.length);
  expect(count("Владелец фирмы")).toBe(bots.filter(({ firm }) => firm).length);
  expect(count("Ищет работу")).toBe(bots.filter(({ jobless }) => jobless).length);

  const worker = hired[0] as (typeof bots)[number];
  const owner = bots[worker.employer ?? 0] as (typeof bots)[number];
  const jobless = bots.find((bot) => bot.jobless) as (typeof bots)[number];
  expect(new Map(describeBot(worker)).get("Работает у бота №")).toBe(
    String((worker.employer ?? 0) + 1),
  );
  expect(worker.wage).toBeGreaterThan(0);
  expect(worker.profession).toBe(owner.profession);
  const card = new Map(describeBot(owner));
  expect(card.get("Работников")).toMatch(/^[1-9]/);
  expect(card.get("Продаёт в среднем за три месяца")).toMatch(/^\d+,\d\d$/);
  expect(owner.firm?.output).toBeGreaterThan(0);
  expect(card.get("Вместе каждый успевает больше, раз")).toMatch(/^1,\d\d$/);
  const speedups = bots.filter(({ firm }) => firm?.workers).map(({ firm }) => firm?.speedup ?? 0);
  expect(firms?.bestSpeedup).toBeCloseTo(Math.max(...speedups), 9);
  expect(firms?.speedup).toBeGreaterThanOrEqual(1);
  expect(firms?.speedup).toBeLessThanOrEqual(firms?.bestSpeedup ?? 0);
  expect(firms?.steadilyBusy).toBeLessThanOrEqual(firms?.busy ?? 0);
  expect(new Map(describeBot(jobless)).get("Работа")).toContain("ищет");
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
      level: 6,
      phoneOwners: 50,
      careerChanges: 1,
    }));
  const month = (day: number, income: number): Stats => ({
    day,
    money: 0,
    gini: 0,
    top10Share: 0,
    hungryShare: 0,
    turnover: 0,
    phonesReplaced: 0,
    phoneShare: 0.25,
    phoneKnownShare: 0.5,
    largestHall: 0,
    largestAudience: 0,
    homes: null,
    life: [],
    goods: [],
    trade: null,
    firms: null,
    traits: {
      resolve: groups(income, day),
      ambition: groups(2 * income, day),
      envy: groups(0, day),
      frugality: groups(0, day),
      ceiling: groups(0, day),
    },
  });
  const months = Array.from({ length: 24 }, (_, i) => month((i + 1) * 30, i < 12 ? 100 : 7));
  expect(summarizeGroups(months, "ambition")[4]?.income).toBe(14);
  expect(summarizeGroups(months, "resolve")[4]).toEqual({
    bots: 200,
    income: 7,
    money: 720,
    satisfaction: 0.5,
    level: 6,
    phoneShare: 0.25,
    changesPer100: 12,
  });
});

test("у мелких цен видны первые цифры, а не ноль", () => {
  expect([12.3456, 0.5, 0.0601, 0.000634].map(price)).toEqual(["12,35", "0,50", "0,06", "0,00063"]);
});

test("дата считается с первого дня первого года", () => {
  expect(formatDate(1)).toBe("Год 1, месяц 1, день 1");
  expect(formatDate(360)).toBe("Год 1, месяц 12, день 30");
  expect(formatDate(361)).toBe("Год 2, месяц 1, день 1");
  expect(formatMonth(390)).toBe("Год 2, месяц 1");
});
