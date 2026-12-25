import type { Simulation } from "./wasm/economy_wasm.js";

export const DAYS_PER_MONTH = 30;
export const MONTHS_PER_YEAR = 12;
const MINOR_UNITS = 100;

/** Порядок совпадает с `Good::ALL` в ядре. */
export const GOODS = [
  { name: "Еда", worker: "Фермеры", color: "#338ced" },
  { name: "Одежда", worker: "Портные", color: "#e76624" },
  { name: "Инструменты", worker: "Инструментальщики", color: "#00a888" },
] as const;

export const TRAINING = { name: "Учатся", color: "#8b939e" } as const;

/** От самых нерешительных к самым решительным, как в ядре. */
export const RESOLVE_GROUPS = [
  "Очень нерешительные",
  "Нерешительные",
  "Средние",
  "Решительные",
  "Очень решительные",
] as const;

export interface GoodStats {
  /** Монет за единицу. */
  price: number;
  output: number;
  workers: number;
  trainees: number;
}

export interface ResolveStats {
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
  resolveGroups: ResolveStats[];
}

/** То, что отдаёт ядро: деньги в минимальных единицах, товары уже в целых единицах. */
interface CoreStats {
  day: number;
  money_supply: number;
  money_gini: number;
  top10_money_share: number;
  hungry_share: number;
  goods: { price: number; output: number; workers: number; trainees: number }[];
  resolve_groups: {
    bots: number;
    money: number;
    income: number;
    satisfaction: number;
    career_changes: number;
  }[];
}

export function readStats(simulation: Simulation): Stats {
  const core: CoreStats = JSON.parse(simulation.statsJson());
  return {
    day: core.day,
    money: core.money_supply / MINOR_UNITS,
    gini: core.money_gini,
    top10Share: core.top10_money_share,
    hungryShare: core.hungry_share,
    goods: core.goods.map(({ price, output, workers, trainees }) => ({
      price: price / MINOR_UNITS,
      output,
      workers,
      trainees,
    })),
    resolveGroups: core.resolve_groups.map((group) => ({
      bots: group.bots,
      money: group.money / MINOR_UNITS,
      income: group.income / MINOR_UNITS,
      satisfaction: group.satisfaction,
      careerChanges: group.career_changes,
    })),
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
  /** Средний доход в день за последний год. */
  income: number;
  /** Деньги на бота на конец последнего месяца. */
  money: number;
  /** Средняя удовлетворённость за последний год, от 0 до 1. */
  satisfaction: number;
  /** Переходов на 100 ботов с начала мира. */
  changesPer100: number;
}

/** Сводит месячные показатели групп решимости. Нужен хотя бы один полный месяц. */
export function summarizeGroups(months: Stats[]): GroupSummary[] {
  const lastYear = months.slice(-MONTHS_PER_YEAR);
  return RESOLVE_GROUPS.map((_, i) => {
    const sum = (rows: Stats[], key: keyof ResolveStats) =>
      rows.reduce((total, row) => total + (row.resolveGroups[i]?.[key] ?? 0), 0);
    const bots = lastYear.at(-1)?.resolveGroups[i]?.bots ?? 0;
    return {
      income: sum(lastYear, "income") / lastYear.length,
      money: sum(lastYear.slice(-1), "money"),
      satisfaction: sum(lastYear, "satisfaction") / lastYear.length,
      changesPer100: (sum(months, "careerChanges") / Math.max(bots, 1)) * 100,
    };
  });
}
