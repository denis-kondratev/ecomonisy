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

export const VIEWS: Record<"professions" | "phones" | "skill", View> = {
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
};
