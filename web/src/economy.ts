import type { Simulation } from "./wasm/economy_wasm.js";

export const DAYS_PER_MONTH = 30;
export const MONTHS_PER_YEAR = 12;
const MINOR_UNITS = 100;

/** Порядок совпадает с `Good::ALL` в ядре. */
export const GOODS = [
  { name: "Еда", worker: "Фермеры", color: "#338ced" },
  { name: "Одежда", worker: "Портные", color: "#e76624" },
  { name: "Инструменты", worker: "Инструментальщики", color: "#00a888" },
  { name: "Развлечения", worker: "Артисты", color: "#d65fb0" },
  { name: "Телефоны", worker: "Мастера по телефонам", color: "#d9a514" },
] as const;

export const TRAINING = { name: "Учатся", color: "#8b939e" } as const;

/** Черты характера, по которым ядро делит ботов на пять групп. Группы – от слабой черты к сильной. */
export const TRAITS = {
  resolve: {
    name: "Решимость",
    hint: "Решимость – готовность бота сменить профессию, когда в другой можно заработать больше.",
    groups: ["Очень нерешительные", "Нерешительные", "Средние", "Решительные", "Очень решительные"],
  },
  ambition: {
    name: "Амбициозность",
    hint:
      "Амбициозность – сколько боту нужно для довольства. Скромному хватает еды и немного сверху, " +
      "амбициозному почти всегда мало, и он охотнее уходит туда, где платят больше.",
    groups: ["Очень скромные", "Скромные", "Средние", "Амбициозные", "Очень амбициозные"],
  },
} as const;

export type Trait = keyof typeof TRAITS;

/** Цены, которые просят продавцы одного товара, в монетах. */
export interface PriceSpread {
  /** Десятая часть продавцов просит не больше. */
  low: number;
  median: number;
  /** Десятая часть продавцов просит не меньше. */
  high: number;
}

export interface GoodStats {
  /** Монет за единицу. `null` – товара в мире ещё нет. */
  price: number | null;
  /** `null` – товар пока никто не делает. */
  asked: PriceSpread | null;
  output: number;
  workers: number;
  trainees: number;
}

export interface TraitStats {
  bots: number;
  /** Монет на бота. */
  money: number;
  /** Монет на бота в день. */
  income: number;
  /** От 0 до 1. */
  satisfaction: number;
  /** Переходов всей группы за месяц. */
  careerChanges: number;
}

export interface Stats {
  day: number;
  /** Всего монет в мире. */
  money: number;
  gini: number;
  top10Share: number;
  hungryShare: number;
  goods: GoodStats[];
  traits: Record<Trait, TraitStats[]>;
}

interface CoreTraitStats {
  bots: number;
  money: number;
  income: number;
  satisfaction: number;
  career_changes: number;
}

/** То, что отдаёт ядро: деньги в минимальных единицах, товары уже в целых единицах. */
interface CoreStats {
  day: number;
  money_supply: number;
  money_gini: number;
  top10_money_share: number;
  hungry_share: number;
  goods: {
    price: number | null;
    asked: PriceSpread | null;
    output: number;
    workers: number;
    trainees: number;
  }[];
  resolve_groups: CoreTraitStats[];
  ambition_groups: CoreTraitStats[];
}

const readGroup = (group: CoreTraitStats): TraitStats => ({
  bots: group.bots,
  money: group.money / MINOR_UNITS,
  income: group.income / MINOR_UNITS,
  satisfaction: group.satisfaction,
  careerChanges: group.career_changes,
});

const readSpread = ({ low, median, high }: PriceSpread): PriceSpread => ({
  low: low / MINOR_UNITS,
  median: median / MINOR_UNITS,
  high: high / MINOR_UNITS,
});

export function readStats(simulation: Simulation): Stats {
  const core: CoreStats = JSON.parse(simulation.statsJson());
  return {
    day: core.day,
    money: core.money_supply / MINOR_UNITS,
    gini: core.money_gini,
    top10Share: core.top10_money_share,
    hungryShare: core.hungry_share,
    goods: core.goods.map(({ price, asked, output, workers, trainees }) => ({
      price: price === null ? null : price / MINOR_UNITS,
      asked: asked && readSpread(asked),
      output,
      workers,
      trainees,
    })),
    traits: {
      resolve: core.resolve_groups.map(readGroup),
      ambition: core.ambition_groups.map(readGroup),
    },
  };
}

export function traineeCount(stats: Stats): number {
  return stats.goods.reduce((sum, good) => sum + good.trainees, 0);
}

/**
 * Проживает до `days` дней, но останавливается, когда выйдет время `budgetMs`: страница не должна
 * замирать. Месячные потоки ядро копит с начала месяца, поэтому `onMonth` зовётся в последний день.
 */
export function advance(
  simulation: Simulation,
  days: number,
  budgetMs: number,
  onMonth: (stats: Stats) => void,
): number {
  const deadline = performance.now() + budgetMs;
  let lived = 0;
  while (lived < days && (lived === 0 || performance.now() < deadline)) {
    simulation.step(1);
    lived++;
    if (simulation.day % DAYS_PER_MONTH === 0) onMonth(readStats(simulation));
  }
  return lived;
}

export interface GroupSummary {
  bots: number;
  /** Средний доход в день за последний год. */
  income: number;
  /** Деньги на бота на конец последнего месяца. */
  money: number;
  /** Средняя удовлетворённость за последний год, от 0 до 1. */
  satisfaction: number;
  /** Переходов на 100 ботов с начала мира. */
  changesPer100: number;
}

/** Сводит месячные показатели групп одной черты. Нужен хотя бы один полный месяц. */
export function summarizeGroups(months: Stats[], trait: Trait): GroupSummary[] {
  const lastYear = months.slice(-MONTHS_PER_YEAR);
  return TRAITS[trait].groups.map((_, i) => {
    const sum = (rows: Stats[], key: keyof TraitStats) =>
      rows.reduce((total, row) => total + (row.traits[trait][i]?.[key] ?? 0), 0);
    const bots = lastYear.at(-1)?.traits[trait][i]?.bots ?? 0;
    return {
      bots,
      income: sum(lastYear, "income") / lastYear.length,
      money: sum(lastYear.slice(-1), "money"),
      satisfaction: sum(lastYear, "satisfaction") / lastYear.length,
      changesPer100: (sum(months, "careerChanges") / Math.max(bots, 1)) * 100,
    };
  });
}
