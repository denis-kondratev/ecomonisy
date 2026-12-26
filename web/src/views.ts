import { GOODS, PHONES, TRAINING } from "./economy";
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

export const VIEWS: Record<
  "professions" | "phones" | "quality" | "skill" | "homes" | "levels",
  View
> = {
  professions: {
    about: "Один кубик – один бот. Низкий серый кубик учится новой профессии.",
    kinds: [
      ...GOODS.map(({ worker, color }) => ({ name: worker, color })),
      { ...TRAINING, low: true },
    ],
    read: (simulation) => {
      const training = simulation.botTraining();
      return simulation.botProfessions().map((good, bot) => (training[bot] ? GOODS.length : good));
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
};
