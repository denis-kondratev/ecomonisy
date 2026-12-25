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

export const VIEWS: Record<"professions" | "phones", View> = {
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
      "Телефоны появляются в начале 3-го года. Почти все знакомые бота живут рядом с ним.",
    kinds: [
      { name: "Без телефона", color: "#4c5563", low: true },
      { name: "С телефоном", color: GOODS[PHONES].color },
    ],
    read: (simulation) => simulation.botPhones(),
  },
};
