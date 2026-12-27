import { create } from "./dom";
import {
  CARRIED,
  CLOSURES,
  CLOTHES,
  FURNITURE,
  GOODS,
  PHONES,
  PROFESSIONS,
  SHOWS,
  type Stats,
  TRAINING,
  traineeCount,
} from "./economy";
import { formatMonth, percent, price, smallPercent, twoDigits, whole } from "./format";

/** Телефонов в первые годы ещё нет, и ноль был бы неправдой. */
const optional = (value: number | null | undefined, format: (value: number) => string) =>
  value == null ? "–" : format(value);

const COLUMNS: { title: string; value: (stats: Stats) => string }[] = [
  { title: "Месяц", value: (stats) => formatMonth(stats.day) },
  ...GOODS.map(({ name }, i) => ({
    title: `${name}: цена`,
    value: (stats: Stats) => optional(stats.goods[i]?.price, price),
  })),
  ...GOODS.map(({ name }, i) => ({
    title: `${name}: цена у дешёвых и дорогих 10%`,
    value: (stats: Stats) => {
      const asked = stats.goods[i]?.asked;
      return asked ? `${price(asked.low)} – ${price(asked.high)}` : "–";
    },
  })),
  ...GOODS.map(({ name }, i) => ({
    title: `${name}: выпуск`,
    value: (stats: Stats) => whole(stats.goods[i]?.output ?? 0),
  })),
  ...PROFESSIONS.map(({ worker }, i) => ({
    title: worker,
    value: (stats: Stats) => whole(stats.goods[i]?.workers ?? 0),
  })),
  ...GOODS.map(({ name }, i) => ({
    title: `${name}: мастеров на 80%`,
    value: (stats: Stats) => whole(stats.goods[i]?.mainMakers ?? 0),
  })),
  ...GOODS.map(({ name }, i) => ({
    title: `${name}: средний опыт`,
    value: (stats: Stats) => percent(stats.goods[i]?.skill ?? 0),
  })),
  ...GOODS.filter((_, i) => i !== SHOWS).map((good) => ({
    title: `${good.name}: машин`,
    value: (stats: Stats) => whole(stats.goods[GOODS.indexOf(good)]?.machines ?? 0),
  })),
  ...[CLOTHES, SHOWS, PHONES, FURNITURE].map((good) => ({
    title: `${GOODS[good]?.name}: качество простых и дорогих 10%`,
    value: ({ goods }: Stats) => {
      const quality = goods[good]?.quality;
      return quality
        ? `${twoDigits(quality.simple.quality)} – ${twoDigits(quality.fine.quality)}`
        : "–";
    },
  })),
  ...[
    { title: "бедных", fifth: 0 },
    { title: "богатых", fifth: 4 },
  ].flatMap(({ title, fifth }) => [
    {
      title: `Дом ${title} 20%, обычных`,
      value: ({ homes }: Stats) => optional(homes?.[fifth]?.size, twoDigits),
    },
    {
      title: `Мебель ${title} 20%, штук`,
      value: ({ homes }: Stats) => optional(homes?.[fifth]?.furniture, twoDigits),
    },
  ]),
  ...[
    { title: "бедных", fifth: 0 },
    { title: "богатых", fifth: 4 },
  ].flatMap(({ title, fifth }) => [
    {
      title: `Уровень жизни ${title} 20%`,
      value: ({ life }: Stats) => optional(life[fifth]?.level, twoDigits),
    },
    {
      title: `Запас ${title} 20%`,
      value: ({ life }: Stats) => optional(life[fifth]?.reserve, percent),
    },
    {
      title: `Болезни ${title} 20%`,
      value: ({ life }: Stats) => optional(life[fifth]?.illness, percent),
    },
  ]),
  { title: "Фирм с работниками", value: ({ firms }) => optional(firms?.firms, whole) },
  { title: "Фирм от двух человек", value: ({ firms }) => optional(firms?.teams, whole) },
  { title: "Вакансий", value: ({ firms }) => optional(firms?.vacancies, whole) },
  { title: "Работников", value: ({ firms }) => optional(firms?.hired, whole) },
  {
    title: "Товар разбирают, мастеров: сейчас и ещё и за три месяца",
    value: ({ firms }) => (firms ? `${whole(firms.busy)} – ${whole(firms.steadilyBusy)}` : "–"),
  },
  { title: "Безработных", value: ({ firms }) => optional(firms?.joblessShare, smallPercent) },
  {
    title: "Работник в день: приносит и получает",
    value: ({ firms }) =>
      firms?.hired ? `${price(firms.contribution)} – ${price(firms.wage)}` : "–",
  },
  {
    title: "Вместе каждый успевает больше, раз: в среднем и в лучшей фирме",
    value: ({ firms }) =>
      firms && firms.speedup !== null && firms.bestSpeedup !== null
        ? `${twoDigits(firms.speedup)} – ${twoDigits(firms.bestSpeedup)}`
        : "–",
  },
  {
    title: "Доля зарплат в выручке фирм",
    value: ({ firms }) => optional(firms?.wageShare, percent),
  },
  { title: "Фирм открылось", value: ({ firms }) => optional(firms?.opened, whole) },
  ...CLOSURES.map((name, i) => ({
    title: `Фирмы: ${name}`,
    value: ({ firms }: Stats) => optional(firms?.closed[i], whole),
  })),
  {
    title: "Списано невыплаченных зарплат, монет",
    value: ({ firms }) => optional(firms?.writtenOff, price),
  },
  ...CARRIED.map((good) => ({
    title: `${GOODS[good].name}: разброс цен между сёлами`,
    value: ({ trade }: Stats) => optional(trade?.spread[good], percent),
  })),
  { title: "Закупки торговцев", value: ({ trade }) => optional(trade?.resold, smallPercent) },
  { title: "Торговцев в дороге", value: ({ trade }) => optional(trade?.onRoad, whole) },
  {
    title: "Денег на жителя: бедное и богатое село",
    value: ({ trade }) =>
      trade ? `${whole(trade.poorestVillage)} – ${whole(trade.richestVillage)}` : "–",
  },
  { title: "Сменили целый телефон", value: (stats) => whole(stats.phonesReplaced) },
  { title: "Тратят за день", value: (stats) => smallPercent(stats.turnover) },
  { title: "Самый большой зал", value: (stats) => whole(stats.largestHall) },
  { title: TRAINING.name, value: (stats) => whole(traineeCount(stats)) },
  { title: "С телефоном", value: (stats) => optional(stats.phoneShare, percent) },
  { title: "Знают о телефоне", value: (stats) => optional(stats.phoneKnownShare, percent) },
  { title: "Голодают", value: (stats) => percent(stats.hungryShare) },
  { title: "Джини", value: (stats) => twoDigits(stats.gini) },
  { title: "У богатых 10%", value: (stats) => percent(stats.top10Share) },
];

/** Те же данные числами. Строки добавляются, только пока таблица открыта. */
export class MonthTable {
  private readonly details = create("details");
  private readonly body = create("tbody");
  private months: Stats[] = [];

  constructor(container: HTMLElement) {
    const table = create("table");
    const head = create("tr");
    for (const { title } of COLUMNS) {
      const cell = create("th", "", title);
      cell.scope = "col";
      head.append(cell);
    }
    const thead = create("thead");
    thead.append(head);
    table.append(thead, this.body);
    const scroll = create("div", "table");
    scroll.tabIndex = 0;
    scroll.append(table);
    this.details.append(create("summary", "", "Все числа по месяцам"), scroll);
    this.details.addEventListener("toggle", () => this.fill());
    container.append(this.details);
  }

  update(months: Stats[]): void {
    this.months = months;
    this.fill();
  }

  /** Новые месяцы сверху. */
  private fill(): void {
    if (!this.details.open) return;
    for (const stats of this.months.slice(this.body.rows.length)) {
      const row = create("tr");
      row.append(...COLUMNS.map(({ value }) => create("td", "", value(stats))));
      this.body.prepend(row);
    }
  }
}
