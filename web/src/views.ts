import { CARRIED, GOODS, PHONES, PROFESSIONS, TRAINING } from "./economy";
import type { Kind } from "./scene";
import type { Simulation } from "./wasm/economy_wasm.js";

/** Способ раскрасить карту. */
interface View {
  about: string;
  kinds: readonly (Kind & { name: string })[];
  /** Номер вида в `kinds` для каждого бота. */
  read: (simulation: Simulation) => Uint8Array;
}

/** Чем светлее, тем опытнее. */
const SKILL_COLORS = ["#343b46", "#2f5d7c", "#2f8fae", "#62c3cf", "#d3f5ee"];

/** Нижние границы качества и цвета, от простых телефонов к лучшим. */
const QUALITY_KINDS = [
  { from: 1, name: "Простой, до 1,5", color: "#7a5a12" },
  { from: 1.5, name: "Получше, 1,5–3", color: "#b98a14" },
  { from: 3, name: "Хороший, 3–6", color: "#efbe3a" },
  { from: 6, name: "Лучший, от 6", color: "#fff2c4" },
];

/** Верхние границы размера дома в процентах от обычного, от тесных к огромным. */
const HOME_KINDS = [
  { to: 50, name: "Меньше половины обычного", color: "#4a4263", low: true },
  { to: 100, name: "Меньше обычного", color: "#6a5cae" },
  { to: 300, name: "До трёх обычных", color: "#9887ef" },
  { to: 1000, name: "До десяти обычных", color: "#c5bbff" },
  { to: Number.POSITIVE_INFINITY, name: "Ещё больше", color: "#f4f1ff" },
];

/** Верхние границы уровня жизни. */
const LEVEL_KINDS = [
  { to: 4, name: "Меньше 4", color: "#5a2a3c", low: true },
  { to: 6, name: "4–6", color: "#98405a" },
  { to: 8, name: "6–8", color: "#cf6f7e" },
  { to: 9, name: "8–9", color: "#eba9a6" },
  { to: Number.POSITIVE_INFINITY, name: "9–10", color: "#fff0e6" },
];

/** Сёла идут рядами по четыре. Соседние должны заметно различаться. */
const VILLAGE_COLORS = [
  ["#338ced", "#e0a63a", "#2f9e83", "#c4628f"],
  ["#c98d5a", "#7b6fd0", "#d05b4a", "#6fae45"],
  ["#4cb3b0", "#b45fc0", "#d9c25a", "#4a76c4"],
  ["#dd7f6a", "#5f9b5a", "#9b8cf0", "#a8763a"],
].flat();

/** Цвета фирм. Фирм бывает и больше, тогда цвета повторяются. */
const FIRM_COLORS = [
  "#338ced",
  "#e76624",
  "#00a888",
  "#d65fb0",
  "#d9a514",
  "#9887ef",
  "#86b83c",
  "#9fe6f5",
];
/** Боты, которые ни на кого не работают и никого не нанимают. */
const FIRMLESS_KINDS = [
  { name: "Работает на себя", color: "#4a525e", low: true },
  { name: "Учится", color: "#2c323b", low: true },
  { name: "Ищет работу", color: "#ff5a4d" },
];

/** Верхние границы цены в селе к средней по всем сёлам. */
const PRICE_KINDS = [
  { to: 0.8, name: "Дешевле на 20% и больше", color: "#2f7fd1" },
  { to: 0.95, name: "Дешевле на 5–20%", color: "#86b6e6" },
  { to: 1.05, name: "Как у всех", color: "#d5dae0" },
  { to: 1.2, name: "Дороже на 5–20%", color: "#eba071" },
  { to: Number.POSITIVE_INFINITY, name: "Дороже на 20% и больше", color: "#d9542b" },
];

const priceView = (good: number): View => ({
  about:
    `${GOODS[good]?.name}: почём вещь одинакового качества в каждом селе по сравнению со средней ценой сёл. ` +
    "Один кубик – один бот, он стоит в своём селе. Низкий серый – в селе этот товар месяц не продавали.",
  kinds: [{ name: "Не продавали", color: "#343b46", low: true }, ...PRICE_KINDS],
  read: (simulation) => {
    const prices = simulation.villagePrices(good);
    const known = prices.filter((price) => price > 0);
    const mean = known.reduce((sum, price) => sum + price, 0) / known.length;
    const kinds = Array.from(prices, (price) =>
      price > 0 ? 1 + PRICE_KINDS.findIndex(({ to }) => price / mean < to) : 0,
    );
    return simulation.botVillages().map((village) => kinds[village] ?? 0);
  },
});

/** Раскраска по цене одного товара. */
export const PRICE_VIEWS = CARRIED.map((good) => ({
  key: `price-${good}`,
  name: `цена: ${GOODS[good].name.toLowerCase()}`,
  view: priceView(good),
}));

export const VIEWS = {
  professions: {
    about: "Один кубик – один бот. Низкий серый кубик учится новой профессии.",
    kinds: [
      ...PROFESSIONS.map(({ worker, color }) => ({ name: worker, color })),
      { ...TRAINING, low: true },
    ],
    read: (simulation) => {
      const training = simulation.botTraining();
      return simulation
        .botProfessions()
        .map((good, bot) => (training[bot] ? PROFESSIONS.length : good));
    },
  },
  phones: {
    about:
      "Один кубик – один бот. Высокий жёлтый кубик – бот с работающим телефоном. " +
      "Телефоны появляются в начале 3-го года. О них узнают от знакомых, у которых телефон уже есть, " +
      "или изредка находят сами. Почти все знакомые бота живут рядом с ним.",
    kinds: [
      { name: "Не знает о телефоне", color: "#343b46", low: true },
      { name: "Знает, но без телефона", color: "#7d8899", low: true },
      { name: "С телефоном", color: GOODS[PHONES].color },
    ],
    read: (simulation) => simulation.botPhones(),
  },
  quality: {
    about:
      "Один кубик – один бот. Чем светлее высокий кубик, тем лучше у бота телефон. Низкий серый – " +
      "без телефона. Кто-то держит простой, пока знакомые не купят заметно лучший.",
    kinds: [{ name: "Без телефона", color: "#343b46", low: true }, ...QUALITY_KINDS],
    read: (simulation) =>
      simulation
        .botPhoneQuality()
        .map((tenths) => QUALITY_KINDS.filter(({ from }) => tenths >= from * 10).length),
  },
  skill: {
    about:
      "Один кубик – один бот. Чем светлее кубик, тем опытнее бот в своём нынешнем деле и тем больше " +
      "успевает за день. Сменив профессию, бот снова начинает почти с нуля.",
    kinds: SKILL_COLORS.map((color, i) => ({ name: `Опыт ${i * 20}–${(i + 1) * 20}%`, color })),
    read: (simulation) =>
      simulation
        .botSkills()
        .map((skill) =>
          Math.min(Math.floor((skill * SKILL_COLORS.length) / 100), SKILL_COLORS.length - 1),
        ),
  },
  homes: {
    about:
      "Один кубик – один бот. Чем светлее кубик, тем больше у бота дом. Обычный дом – это год работы " +
      "строителя, такой был у каждого в первый день. За год дом изнашивается на 5%.",
    kinds: HOME_KINDS,
    read: (simulation) =>
      Uint8Array.from(simulation.botHomes(), (size) => HOME_KINDS.findIndex(({ to }) => size < to)),
  },
  levels: {
    about:
      "Один кубик – один бот. Чем светлее кубик, тем больше потребностей у бота закрыто, всего их десять. " +
      "Не все тёмные кубики бедны: у кого-то низкий личный потолок, и большего ему не нужно. " +
      "Нажмите на кубик, чтобы это увидеть.",
    kinds: LEVEL_KINDS,
    read: (simulation) =>
      Uint8Array.from(simulation.botLevels(), (level) =>
        LEVEL_KINDS.findIndex(({ to }) => level < to),
      ),
  },
  villages: {
    about:
      "Один кубик – один бот. Мир поделён на 16 сёл, у каждого свой рынок, свои цены и своя земля: где-то " +
      "лучше растёт еда, где-то удобнее шить. До соседнего села – шестая часть рабочего дня.",
    kinds: VILLAGE_COLORS.map((color, i) => ({ name: `Село ${i + 1}`, color })),
    read: (simulation) => simulation.botVillages(),
  },
  firms: {
    about:
      "Один кубик – один бот. Высокий столбик – владелец фирмы, обычные кубики того же цвета – его работники. " +
      "Цветов восемь, поэтому у разных фирм они иногда совпадают. Работник может жить и в другом селе.",
    kinds: [
      ...FIRMLESS_KINDS,
      ...FIRM_COLORS.map((color) => ({ name: "Владелец фирмы", color, tall: true })),
      ...FIRM_COLORS.map((color) => ({ name: "Работник, цвет как у владельца", color })),
    ],
    read: (simulation) => {
      const training = simulation.botTraining();
      return Uint8Array.from(simulation.botFirms(), (owner, bot) => {
        if (owner === -2) return 2;
        if (owner < 0) return training[bot] ? 1 : 0;
        const color = FIRMLESS_KINDS.length + (owner % FIRM_COLORS.length);
        return owner === bot ? color : color + FIRM_COLORS.length;
      });
    },
  },
} satisfies Record<string, View>;

export const findView = (key: string): View =>
  PRICE_VIEWS.find((option) => option.key === key)?.view ??
  VIEWS[key as keyof typeof VIEWS] ??
  VIEWS.professions;
