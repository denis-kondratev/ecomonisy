import type { Simulation } from "./wasm/economy_wasm.js";

export const DAYS_PER_MONTH = 30;
export const MONTHS_PER_YEAR = 12;
/** Минимальных единиц в монете, как `COIN` в ядре. */
export const MINOR_UNITS = 100_000;

/** Порядок совпадает с `Good::ALL` в ядре. */
export const GOODS = [
  { name: "Еда", worker: "Фермеры", color: "#338ced" },
  { name: "Одежда", worker: "Портные", color: "#e76624" },
  { name: "Инструменты", worker: "Инструментальщики", color: "#00a888" },
  { name: "Развлечения", worker: "Артисты", color: "#d65fb0" },
  { name: "Телефоны", worker: "Мастера по телефонам", color: "#d9a514" },
  { name: "Дом", worker: "Строители", color: "#9887ef" },
  { name: "Мебель", worker: "Столяры", color: "#86b83c" },
  { name: "Лечение", worker: "Врачи", color: "#c02942" },
  { name: "Уроки", worker: "Учителя", color: "#9fe6f5" },
] as const;

/** Десятая профессия. Своего товара и цены у торговца нет. */
const TRADE = { name: "Торговля", worker: "Торговцы", color: "#b98b66" } as const;

/** Все профессии, первые – в порядке `GOODS`. */
export const PROFESSIONS = [...GOODS, TRADE] as const;

/** Что торговцы возят между сёлами: номера в `GOODS`. */
export const CARRIED = [0, 1, 2, 4, 6] as const;

/** Номера в `GOODS`. */
export const CLOTHES = 1;
export const SHOWS = 3;
export const PHONES = 4;
export const FURNITURE = 6;

/** Самый высокий личный потолок, как `TOP_LEVEL` в ядре. */
const TOP_LEVEL = 12;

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
  envy: {
    name: "Завистливость",
    hint:
      "Завистливость – насколько боту хочется не отстать от знакомых. Чем больше знакомых с телефоном, " +
      "тем сильнее завистливый хочет такой же.",
    groups: [
      "Совсем независтливые",
      "Независтливые",
      "Средние",
      "Завистливые",
      "Очень завистливые",
    ],
  },
  frugality: {
    name: "Бережливость",
    hint:
      "Бережливость – насколько бот сдерживает желания, пока не накопил запас: денег на полгода еды, " +
      "одежды, жилья и врача. Когда запас есть, бережливый живёт как все.",
    groups: ["Очень расточительные", "Расточительные", "Средние", "Бережливые", "Очень бережливые"],
  },
  ceiling: {
    name: "Личный потолок",
    hint:
      "Личный потолок – до какой по счёту потребности боту всё это нужно. Кому-то хватает еды, одежды и " +
      "дома, а кому-то нужен ещё и статус. Выше потолка бот ничего не хочет, даже если богат.",
    groups: ["Очень низкий", "Низкий", "Средний", "Высокий", "Очень высокий"],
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

/** Вещи одного уровня. Цена – в монетах. */
export interface Tier {
  quality: number;
  price: number;
}

/** Что покупали за месяц. */
export interface QualityStats {
  mean: number;
  /** Самая простая десятая часть проданного и самая дорогая. */
  simple: Tier;
  fine: Tier;
  /** Среднее качество у каждой пятой части ботов по деньгам, от бедных к богатым. `null` – не покупали. */
  fifths: (number | null)[];
}

export interface GoodStats {
  /** Монет за единицу. `null` – товара в мире ещё нет. */
  price: number | null;
  /** `null` – товар пока никто не делает. */
  asked: PriceSpread | null;
  output: number;
  workers: number;
  trainees: number;
  /** Сколько самых крупных мастеров вместе дают 80% товара, у артистов – 80% проданных билетов. */
  mainMakers: number;
  /** Средний опыт работников, от 0 до 1. */
  skill: number;
  /** Машин у всех работников вместе. */
  machines: number;
  /** `null` – за месяц ничего не купили или у товара не бывает качества. */
  quality: QualityStats | null;
}

/** Среднее на бота. */
export interface HomeStats {
  /** Размер дома, 1 – обычный. */
  size: number;
  /** Вещей. */
  furniture: number;
}

/** Среднее на бота. */
export interface LifeStats {
  /** Сколько потребностей закрыто и сколько хочется закрыть. */
  level: number;
  desired: number;
  /** Насколько закрыт запас денег, от 0 до 1. */
  reserve: number;
  /** Тяжесть болезней, от 0 до 1. */
  illness: number;
}

/** Сёла и торговля между ними. */
export interface TradeStats {
  /** Какую долю от купленного для себя торговцы закупили за месяц. */
  resold: number;
  /** Торговцев в дороге. */
  onRoad: number;
  /** Насколько сёла расходятся в цене каждого товара. `null` – не возят или почти нигде не продавали. */
  spread: (number | null)[];
  /** Монет на жителя. */
  poorestVillage: number;
  richestVillage: number;
}

/** Почему закрываются фирмы, в порядке `ClosureReason::ALL` ядра. */
export const CLOSURES = [
  "разорились",
  "невыгодны владельцу",
  "остались без людей",
  "никого не наняли",
] as const;

/** Фирмы и работа. */
export interface FirmStats {
  /** Фирмы, где есть хотя бы один работник и хотя бы два. */
  firms: number;
  teams: number;
  largest: number;
  vacancies: number;
  hired: number;
  /** Средняя за месяц доля безработных. */
  joblessShare: number;
  /** Мастера, у кого товар разбирают сейчас и у кого ещё и в среднем за три месяца. */
  busy: number;
  steadilyBusy: number;
  /** Мастера, чьё дело приносит меньше, чем стоит еда. */
  poorMasters: number;
  /** За месяц. Закрытые – по порядку `CLOSURES`. */
  opened: number;
  closed: number[];
  /** Монет в день: сколько работник получает и сколько приносит. */
  wage: number;
  contribution: number;
  /** Во сколько раз больше успевает каждый в фирмах: в среднем и в лучшей. `null` – никто не нанят. */
  speedup: number | null;
  bestSpeedup: number | null;
  /** Доля зарплат в выручке фирм. `null` – выручки не было. */
  wageShare: number | null;
  /** Монет, которые фирмы остались должны, а потом не заплатили, за месяц. */
  writtenOff: number;
}

/** Фирма одного владельца. Деньги – в монетах. */
export interface Firm {
  workers: number;
  hasVacancy: boolean;
  /** Ставка в день за единицу силы. */
  wage: number;
  money: number;
  /** Сколько работники вместе приносят и получают за день. */
  contribution: number;
  payroll: number;
  /** Продажи за день, недавние и за три месяца, и сколько все вместе могут сделать, в штуках. */
  sales: number;
  steadySales: number;
  output: number;
  /** Во сколько раз больше успевает сегодня каждый, чем успел бы один. */
  speedup: number;
}

/** Повозка торговца. */
export interface Cart {
  /** Номер в `GOODS`. `null` – пустая. */
  cargo: number | null;
  units: number;
  /** Куда едет. `null` – стоит в селе. */
  heading: number | null;
  daysLeft: number;
}

/** Один бот. */
export interface Bot {
  /** Номер в `PROFESSIONS`. */
  profession: number;
  training: boolean;
  /** Монет. */
  money: number;
  /** Монет в день, в среднем за последнее время. */
  income: number;
  /** Опыт в нынешнем деле, от 0 до 1. */
  skill: number;
  machines: number;
  careerChanges: number;
  /** Качество работающего телефона. `null` – телефона нет. */
  phone: number | null;
  /** Размер дома, 1 – обычный. */
  home: number;
  furniture: number;
  /** `null` – мебели нет. */
  furnitureQuality: number | null;
  /** Тяжесть болезни, от 0 до 1. */
  illness: number;
  /** На сколько месяцев обычной жизни хватит денег. `null` – бот пока ничего не тратил. */
  reserveMonths: number | null;
  /** Сколько потребностей закрыто, сколько нужно самому боту и сколько хочется, глядя на знакомых. */
  level: number;
  ceiling: number;
  desired: number;
  /** Родное село и село, где бот сейчас. Нумерация с нуля. В дороге – то, из которого он выехал. */
  homeVillage: number;
  village: number;
  /** `null` – бот не торгует. */
  cart: Cart | null;
  /** На кого работает: номер с нуля. `null` – на себя или ни на кого. */
  employer: number | null;
  /** Зарплата за здоровый день, монет. */
  wage: number;
  jobless: boolean;
  /** `null` – фирмы нет. */
  firm: Firm | null;
  /** Склонность к риску, от 0 до 1. */
  risk: number;
  /** Черты характера, от 0 до 1. */
  traits: Record<Trait, number>;
}

export interface TraitStats {
  bots: number;
  /** Монет на бота. */
  money: number;
  /** Монет на бота в день. */
  income: number;
  /** От 0 до 1. */
  satisfaction: number;
  /** Сколько потребностей закрыто. */
  level: number;
  /** Ботов с работающим телефоном. */
  phoneOwners: number;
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
  /** Какую долю всех денег тратят за день. */
  turnover: number;
  /** Целые телефоны, которые за месяц сменили на лучшие. */
  phonesReplaced: number;
  /** Доля ботов с работающим телефоном. `null` – телефонов в мире ещё нет. */
  phoneShare: number | null;
  /** Доля ботов, которые знают о телефоне. `null` – телефонов в мире ещё нет. */
  phoneKnownShare: number | null;
  /** Мест в самом большом зале. */
  largestHall: number;
  /** Зрителей в день у самого популярного артиста. */
  largestAudience: number;
  /** Пять равных частей ботов по деньгам, от бедных к богатым. `null` – домов в этом мире нет. */
  homes: HomeStats[] | null;
  /** Те же пять частей. */
  life: LifeStats[];
  /** По порядку `PROFESSIONS`. */
  goods: GoodStats[];
  /** `null` – сёл в этом мире нет. */
  trade: TradeStats | null;
  /** `null` – в этом мире не нанимают. */
  firms: FirmStats | null;
  traits: Record<Trait, TraitStats[]>;
}

interface CoreTraitStats {
  bots: number;
  money: number;
  income: number;
  satisfaction: number;
  level: number;
  phone_owners: number;
  career_changes: number;
}

/** То, что отдаёт ядро: деньги в минимальных единицах, товары уже в целых единицах. */
interface CoreStats {
  day: number;
  money_supply: number;
  money_gini: number;
  top10_money_share: number;
  hungry_share: number;
  turnover: number;
  phones_replaced: number;
  phone_owners: number;
  phone_known: number;
  largest_hall: number;
  largest_audience: number;
  homes: HomeStats[] | null;
  life: LifeStats[];
  goods: {
    price: number | null;
    asked: PriceSpread | null;
    output: number;
    workers: number;
    trainees: number;
    main_makers: number;
    skill: number;
    machines: number;
    quality: QualityStats | null;
  }[];
  trade: {
    resold: number;
    on_road: number;
    spread: (number | null)[];
    poorest_village: number;
    richest_village: number;
  } | null;
  firms: {
    firms: number;
    teams: number;
    largest: number;
    vacancies: number;
    hired: number;
    jobless_share: number;
    busy: number;
    steadily_busy: number;
    poor_masters: number;
    opened: number;
    closed: number[];
    wage: number;
    contribution: number;
    speedup: number | null;
    best_speedup: number | null;
    wage_share: number | null;
    written_off: number;
  } | null;
  resolve_groups: CoreTraitStats[];
  ambition_groups: CoreTraitStats[];
  envy_groups: CoreTraitStats[];
  frugality_groups: CoreTraitStats[];
  ceiling_groups: CoreTraitStats[];
}

const readGroup = (group: CoreTraitStats): TraitStats => ({
  bots: group.bots,
  money: group.money / MINOR_UNITS,
  income: group.income / MINOR_UNITS,
  satisfaction: group.satisfaction,
  level: group.level,
  phoneOwners: group.phone_owners,
  careerChanges: group.career_changes,
});

const readSpread = ({ low, median, high }: PriceSpread): PriceSpread => ({
  low: low / MINOR_UNITS,
  median: median / MINOR_UNITS,
  high: high / MINOR_UNITS,
});

const readTier = ({ quality, price }: Tier): Tier => ({ quality, price: price / MINOR_UNITS });

const readQuality = (stats: QualityStats): QualityStats => ({
  ...stats,
  simple: readTier(stats.simple),
  fine: readTier(stats.fine),
});

export function readStats(simulation: Simulation): Stats {
  const core: CoreStats = JSON.parse(simulation.statsJson());
  const population = core.resolve_groups.reduce((sum, { bots }) => sum + bots, 0);
  const phonesExist = core.goods[PHONES]?.price != null;
  return {
    day: core.day,
    money: core.money_supply / MINOR_UNITS,
    gini: core.money_gini,
    top10Share: core.top10_money_share,
    hungryShare: core.hungry_share,
    turnover: core.turnover,
    phonesReplaced: core.phones_replaced,
    phoneShare: phonesExist ? core.phone_owners / population : null,
    phoneKnownShare: phonesExist ? core.phone_known / population : null,
    largestHall: core.largest_hall,
    largestAudience: core.largest_audience,
    homes: core.homes,
    life: core.life,
    goods: core.goods.map((good) => ({
      price: good.price === null ? null : good.price / MINOR_UNITS,
      asked: good.asked && readSpread(good.asked),
      output: good.output,
      workers: good.workers,
      trainees: good.trainees,
      mainMakers: good.main_makers,
      skill: good.skill,
      machines: good.machines,
      quality: good.quality && readQuality(good.quality),
    })),
    trade: core.trade && {
      resold: core.trade.resold,
      onRoad: core.trade.on_road,
      spread: core.trade.spread,
      poorestVillage: core.trade.poorest_village / MINOR_UNITS,
      richestVillage: core.trade.richest_village / MINOR_UNITS,
    },
    firms: core.firms && {
      firms: core.firms.firms,
      teams: core.firms.teams,
      largest: core.firms.largest,
      vacancies: core.firms.vacancies,
      hired: core.firms.hired,
      joblessShare: core.firms.jobless_share,
      busy: core.firms.busy,
      steadilyBusy: core.firms.steadily_busy,
      poorMasters: core.firms.poor_masters,
      opened: core.firms.opened,
      closed: core.firms.closed,
      wage: core.firms.wage / MINOR_UNITS,
      contribution: core.firms.contribution / MINOR_UNITS,
      speedup: core.firms.speedup,
      bestSpeedup: core.firms.best_speedup,
      wageShare: core.firms.wage_share,
      writtenOff: core.firms.written_off / MINOR_UNITS,
    },
    traits: {
      resolve: core.resolve_groups.map(readGroup),
      ambition: core.ambition_groups.map(readGroup),
      envy: core.envy_groups.map(readGroup),
      frugality: core.frugality_groups.map(readGroup),
      ceiling: core.ceiling_groups.map(readGroup),
    },
  };
}

interface CoreBot {
  money: number;
  income: number;
  skill: number;
  machines: number;
  career_changes: number;
  has_phone: boolean;
  phone_quality: number;
  furniture: number;
  furniture_quality: number;
  illness: number;
  essential_spending: number;
  level: number;
  ceiling: number;
  desired_level: number;
  home_village: number;
  village: number;
  cart: {
    cargo: string | null;
    units: number;
    heading: number | null;
    days_left: number;
  } | null;
  employer: number | null;
  wage: number;
  jobless: boolean;
  firm: {
    workers: number;
    has_vacancy: boolean;
    wage: number;
    money: number;
    contribution: number;
    payroll: number;
    sales: number;
    steady_sales: number;
    output: number;
    speedup: number;
  } | null;
  risk: number;
  resolve: number;
  ambition: number;
  envy: number;
  frugality: number;
}

/** Как ядро называет товары, в порядке `GOODS`. */
const CARGO_NAMES = ["food", "clothes", "tools", "shows", "phones", "housing", "furniture"];

export function readBot(simulation: Simulation, bot: number): Bot {
  const core: CoreBot = JSON.parse(simulation.botJson(bot));
  return {
    profession: simulation.botProfessions()[bot] ?? 0,
    training: simulation.botTraining()[bot] === 1,
    money: core.money / MINOR_UNITS,
    income: core.income / MINOR_UNITS,
    skill: core.skill,
    machines: core.machines,
    careerChanges: core.career_changes,
    phone: core.has_phone ? core.phone_quality : null,
    home: (simulation.botHomes()[bot] ?? 0) / 100,
    furniture: core.furniture,
    furnitureQuality: core.furniture > 0 ? core.furniture_quality : null,
    illness: core.illness,
    reserveMonths:
      core.essential_spending > 0 ? core.money / core.essential_spending / DAYS_PER_MONTH : null,
    level: core.level,
    ceiling: core.ceiling,
    desired: core.desired_level,
    homeVillage: core.home_village,
    village: core.village,
    cart: core.cart && {
      cargo: core.cart.cargo === null ? null : CARGO_NAMES.indexOf(core.cart.cargo),
      units: core.cart.units,
      heading: core.cart.heading,
      daysLeft: core.cart.days_left,
    },
    employer: core.employer,
    wage: core.wage / MINOR_UNITS,
    jobless: core.jobless,
    firm: core.firm && {
      workers: core.firm.workers,
      hasVacancy: core.firm.has_vacancy,
      wage: core.firm.wage / MINOR_UNITS,
      money: core.firm.money / MINOR_UNITS,
      contribution: core.firm.contribution / MINOR_UNITS,
      payroll: core.firm.payroll / MINOR_UNITS,
      sales: core.firm.sales,
      steadySales: core.firm.steady_sales,
      output: core.firm.output,
      speedup: core.firm.speedup,
    },
    risk: core.risk,
    traits: {
      resolve: core.resolve,
      ambition: core.ambition,
      envy: core.envy,
      frugality: core.frugality,
      ceiling: (core.ceiling - 1) / (TOP_LEVEL - 1),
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
  /** Среднее число закрытых потребностей на конец последнего месяца. */
  level: number;
  /** Доля группы с работающим телефоном на конец последнего месяца. */
  phoneShare: number;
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
      level: sum(lastYear.slice(-1), "level"),
      phoneShare: sum(lastYear.slice(-1), "phoneOwners") / Math.max(bots, 1),
      changesPer100: (sum(months, "careerChanges") / Math.max(bots, 1)) * 100,
    };
  });
}
