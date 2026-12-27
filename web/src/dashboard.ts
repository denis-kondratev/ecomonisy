import { MonthlyChart, type Series } from "./chart";
import { create, section } from "./dom";
import {
  CARRIED,
  CLOSURES,
  CLOTHES,
  DAYS_PER_MONTH,
  type FirmStats,
  FURNITURE,
  GOODS,
  type HomeStats,
  type LifeStats,
  MONTHS_PER_YEAR,
  PHONES,
  PROFESSIONS,
  type PriceSpread,
  type QualityStats,
  SHOWS,
  type Stats,
  TRAINING,
  TRAITS,
  type TradeStats,
  type Trait,
  traineeCount,
} from "./economy";
import { compact, percent, price, priceAxis, smallPercent, twoDigits, whole } from "./format";
import { MonthTable } from "./table";
import { TraitComparison } from "./traits";

/** Показатели всего мира не должны выглядеть как один из товаров. */
const NEUTRAL = "#d5dae0";
const SMALL = 120;
const FIRM_COLOR = "#7fb2e5";
const PALE_COLOR = "#5d6b7d";
/** По порядку `CLOSURES`. */
const CLOSURE_COLORS = ["#ff5a4d", "#e0a63a", "#7fb2e5", "#5d6b7d"];
const YEAR_DAYS = DAYS_PER_MONTH * MONTHS_PER_YEAR;
/** Группы от слабой черты к сильной: чем сильнее черта, тем светлее линия. */
const GROUP_COLORS = ["#6b5310", "#977414", "#c39518", "#ecbf45", "#fff0c2"];

/** Пятые части ботов по деньгам, от бедных к богатым. */
const WEALTH_NAMES = ["Беднейшие", "Бедные", "Средние", "Богатые", "Богатейшие"];
const WEALTH_COLORS = ["#2b5c4c", "#2f8468", "#37ae86", "#74d3ae", "#d3f7e6"];

/** Все графики справа от мира. */
export class Dashboard {
  private readonly charts: MonthlyChart[];
  private readonly traits: TraitComparison;
  private readonly table: MonthTable;
  private readonly period: HTMLSelectElement;
  private history: Stats[] = [];

  constructor(container: HTMLElement, start: Stats) {
    const label = create("label", "period", "Графики за ");
    this.period = create("select");
    // Скачок цен в начале мира сплющивает всё, что было потом: за последние годы видно подробнее.
    this.period.append(new Option("всё время", ""), new Option("последние 3 года", "36"));
    this.period.addEventListener("change", () => this.updateCharts());
    label.append(this.period);
    container.append(label);

    const add = (title: string, hint: string) => {
      const { root, grid } = section(title, hint);
      container.append(root);
      return grid;
    };

    const professions = add(
      "Кто кем работает",
      "Число ботов в каждой профессии на конец месяца, вместе с работниками фирм.",
    );
    professions.classList.add("single");
    const firms = add(
      "Фирмы и работа",
      "Мастер, чей товар разбирают, нанимает работников, платит им и сам ищет, какая зарплата нужна. Уволенный " +
        "ищет работу или открывает своё дело. Работник приносит больше, чем получает, – иначе его увольняют. " +
        "Чем больше людей работает вместе, тем больше успевает каждый. " +
        "Закрытые фирмы – за последние 12 месяцев.",
    );
    const trade = add(
      "Сёла и торговцы",
      "В каждом селе свои цены. Торговец закупает товар там, где дешевле, и везёт туда, где дороже. В пути он " +
        "ничего не продаёт, а если просчитался – продаёт в убыток. Разброс цен показывает, насколько сёла " +
        "расходятся: 10% – обычное отличие от средней цены.",
    );
    const makers = add(
      "Сколько мастеров кормят весь мир",
      "Сколько самых крупных мастеров вместе делают 80% товара за месяц, у артистов – продают 80% билетов. " +
        "Чем ниже линия, тем меньше людей обслуживают всех. У каждого товара своя шкала.",
    );
    const growth = add(
      "Развитие мастеров",
      "Опыт растёт с работой и забывается без неё, 100% – втрое больше выпуска, чем у новичка. " +
        "Машины собирают из инструментов: комбайн, станок, линия. Зал артиста растёт, " +
        "когда проданы все места, и сжимается, когда нет. Артист может выступать и не каждый день: тогда " +
        "зрителей в день меньше, чем мест.",
    );
    const phones = add(
      "Мода на телефон",
      "Какая доля ботов ходит с работающим телефоном. Телефоны появляются в начале 3-го года и служат около " +
        "двух лет. О телефоне узнают от знакомых, поэтому линия «знают о нём» растёт постепенно. " +
        "Чем светлее линия, тем сильнее черта характера. Крайние группы по амбициозности малы, " +
        "поэтому их линии скачут.",
    );
    phones.classList.add("wide");
    const tiers = add(
      "Простое и дорогое",
      "Качество 1 – простая вещь, 4 – вдвое полезнее, но делать её вчетверо дольше. Дорогие – лучшая десятая " +
        "часть проданного за месяц, простые – простейшая. Лучшее, на что способен новичок, – 2, самый " +
        "опытный – 10. Что делать, каждый мастер ищет сам. Если продаж мало, линии скачут.",
    );
    const buyers = add(
      "Кто что покупает",
      "Среднее качество купленного за месяц. Все боты по деньгам поделены на пять равных частей, " +
        "чем светлее линия, тем они богаче. Разрыв в линии – за месяц эта часть ничего не купила.",
    );
    const homes = add(
      "Дом и мебель",
      "Дом чинят и достраивают строители, без ремонта он теряет 5% в год. 1 – обычный дом, год работы одного " +
        "строителя. Чем больше дом, тем больше мест для мебели: в обычном – десять. Все боты по деньгам " +
        "поделены на пять равных частей, чем светлее линия, тем они богаче.",
    );
    homes.classList.add("wide");
    const life = add(
      "Уровень жизни, запас и здоровье",
      "Уровень – сколько потребностей закрыто: еда, одежда, дом, здоровье, запас денег, связь, удобство, " +
        "радость, развитие, статус. Всего десять, наполовину закрытая считается за половину. Хотят – " +
        "личный потолок, а завистливые смотрят ещё и на знакомых. Запас – деньги на полгода еды, одежды, " +
        "жилья и врача. Все боты по деньгам поделены на пять равных частей, чем светлее линия, тем они богаче.",
    );
    const prices = add(
      "Цены",
      "Средняя цена единицы товара за месяц, в монетах. У каждого товара своя шкала.",
    );
    const spread = add(
      "Насколько продавцы расходятся в цене",
      "Каждый продавец ищет цену сам. Самые дешёвые 10% продавцов просят не больше нижней линии, самые дорогие " +
        "10% – не меньше верхней, жирная линия делит всех пополам. Шкала начинается не с нуля.",
    );
    const output = add(
      "Выпуск",
      "Сколько единиц товара сделано за месяц. У дома это дни работы строителей, вместе с простоем: " +
        "непроданный день пропадает. Так же считаются дни врачей и учителей. У каждого товара своя шкала.",
    );
    const people = add(
      "Голод и неравенство",
      `Во всём мире ${whole(start.money)} монет, и новых пока никто не выпускает. Индекс Джини: ` +
        "0 – деньги у всех поровну, 1 – все деньги у одного.",
    );

    const perGood = (grid: HTMLElement, key: "price" | "output" | "mainMakers", unit: string) =>
      GOODS.map(
        ({ name, color }, i) =>
          new MonthlyChart(grid, {
            title: name,
            series: [
              {
                name: unit,
                color,
                value: ({ day, goods }) => (day === 0 ? null : (goods[i]?.[key] ?? null)),
              },
            ],
            format: key === "price" ? price : whole,
            axisFormat: key === "price" ? priceAxis : compact,
            height: SMALL,
            minTop: 0,
          }),
      );
    // Самые дешёвые и самые дорогие – того же цвета, но бледнее: это один товар.
    const asked = (name: string, color: string, i: number, key: keyof PriceSpread) => ({
      name,
      color,
      thin: key !== "median",
      value: ({ day, goods }: Stats) => (day === 0 ? null : (goods[i]?.asked?.[key] ?? null)),
    });
    const spreads = GOODS.map(
      ({ name, color }, i) =>
        new MonthlyChart(spread, {
          title: name,
          series: [
            asked("дорогие", `${color}b0`, i, "high"),
            asked("середина", color, i, "median"),
            asked("дешёвые", `${color}b0`, i, "low"),
          ],
          format: price,
          axisFormat: priceAxis,
          height: SMALL,
          minTop: 0,
          fit: true,
          bandFill: `${color}38`,
        }),
    );
    const ownerSeries = (trait: Trait): Series[] =>
      TRAITS[trait].groups.map((name, i) => ({
        name,
        color: GROUP_COLORS[i] ?? NEUTRAL,
        value: ({ phoneShare, traits }: Stats) => {
          const group = traits[trait][i];
          return phoneShare === null || !group?.bots ? null : group.phoneOwners / group.bots;
        },
      }));
    const qualityLine =
      (good: number, pick: (stats: QualityStats) => number | null | undefined) =>
      ({ goods }: Stats) => {
        const quality = goods[good]?.quality;
        return quality ? (pick(quality) ?? null) : null;
      };
    const tierChart = (good: number, key: "quality" | "price") => {
      const { name, color } = GOODS[good] as (typeof GOODS)[number];
      return new MonthlyChart(tiers, {
        title: `${name}: ${key === "quality" ? "качество" : "цена, монет"}`,
        series: [
          { name: "дорогие", color, value: qualityLine(good, ({ fine }) => fine[key]) },
          {
            name: "простые",
            color: NEUTRAL,
            value: qualityLine(good, ({ simple }) => simple[key]),
          },
        ],
        format: key === "price" ? price : twoDigits,
        axisFormat: key === "price" ? priceAxis : compact,
        height: SMALL,
        minTop: key === "quality" ? 2 : 0,
      });
    };
    const buyerChart = (good: number) =>
      new MonthlyChart(buyers, {
        title: GOODS[good]?.name ?? "",
        series: WEALTH_NAMES.map((name, i) => ({
          name,
          color: WEALTH_COLORS[i] ?? NEUTRAL,
          value: qualityLine(good, ({ fifths }) => fifths[i]),
        })),
        format: twoDigits,
        axisFormat: compact,
        height: SMALL,
        minTop: 2,
      });
    const homeChart = (title: string, key: keyof HomeStats, minTop: number) =>
      new MonthlyChart(homes, {
        title,
        series: WEALTH_NAMES.map((name, i) => ({
          name,
          color: WEALTH_COLORS[i] ?? NEUTRAL,
          value: ({ homes }) => homes?.[i]?.[key] ?? null,
        })),
        format: twoDigits,
        axisFormat: compact,
        height: SMALL,
        minTop,
      });
    const lifeChart = (
      title: string,
      key: keyof LifeStats,
      format: (value: number) => string,
      minTop: number,
    ) =>
      new MonthlyChart(life, {
        title,
        series: WEALTH_NAMES.map((name, i) => ({
          name,
          color: WEALTH_COLORS[i] ?? NEUTRAL,
          // Пока никто не тратил, о запасе и уровне судить рано.
          value: ({ day, life }) => (day === 0 ? null : (life[i]?.[key] ?? null)),
        })),
        format,
        axisFormat: format === percent ? percent : compact,
        height: SMALL,
        minTop,
      });
    const share = (title: string, unit: string, minTop: number, value: Series["value"]) =>
      new MonthlyChart(people, {
        title,
        series: [{ name: unit, color: NEUTRAL, value }],
        format: percent,
        axisFormat: percent,
        height: SMALL,
        minTop,
      });

    const tradeLine =
      (pick: (stats: TradeStats) => number | null | undefined): Series["value"] =>
      ({ day, trade }) =>
        day === 0 || !trade ? null : (pick(trade) ?? null);

    const firmLine =
      (pick: (stats: FirmStats) => number | null | undefined): Series["value"] =>
      ({ day, firms }) =>
        day === 0 || !firms ? null : (pick(firms) ?? null);
    /** Закрытий мало, поэтому показываем сумму за год, а не за месяц. */
    const closedInYear =
      (reason: number): Series["value"] =>
      ({ day }) => {
        const year = this.history.filter(
          (month) => month.day > day - YEAR_DAYS && month.day <= day,
        );
        if (day === 0 || !year.some((month) => month.firms)) return null;
        return year.reduce((sum, month) => sum + (month.firms?.closed[reason] ?? 0), 0);
      };

    this.charts = [
      new MonthlyChart(professions, {
        title: "Ботов",
        series: [
          ...PROFESSIONS.map(({ worker, color }, i) => ({
            name: worker,
            color,
            value: ({ goods }: Stats) => goods[i]?.workers ?? null,
          })),
          { ...TRAINING, value: traineeCount },
        ],
        format: whole,
        axisFormat: whole,
        height: 190,
        minTop: 0,
      }),
      new MonthlyChart(firms, {
        title: "Фирмы",
        series: [
          { name: "с работниками", color: FIRM_COLOR, value: firmLine(({ firms }) => firms) },
          { name: "от двух человек", color: NEUTRAL, value: firmLine(({ teams }) => teams) },
          {
            name: "ищут работника",
            color: PALE_COLOR,
            value: firmLine(({ vacancies }) => vacancies),
          },
        ],
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 5,
      }),
      new MonthlyChart(firms, {
        title: "Работники",
        series: [
          { name: "всего", color: FIRM_COLOR, value: firmLine(({ hired }) => hired) },
          {
            name: "в самой большой фирме",
            color: NEUTRAL,
            value: firmLine(({ largest }) => largest),
          },
        ],
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 5,
      }),
      new MonthlyChart(firms, {
        title: "Безработные",
        series: [
          { name: "ботов", color: "#ff5a4d", value: firmLine(({ joblessShare }) => joblessShare) },
        ],
        format: smallPercent,
        axisFormat: smallPercent,
        height: SMALL,
        minTop: 0.01,
      }),
      new MonthlyChart(firms, {
        title: "Работник за день, монет",
        series: [
          {
            name: "приносит",
            color: NEUTRAL,
            value: firmLine(({ hired, contribution }) => (hired ? contribution : null)),
          },
          {
            name: "получает",
            color: FIRM_COLOR,
            value: firmLine(({ hired, wage }) => (hired ? wage : null)),
          },
        ],
        format: price,
        axisFormat: priceAxis,
        height: SMALL,
        minTop: 0,
      }),
      new MonthlyChart(firms, {
        title: "Во сколько раз больше успевает каждый",
        series: [
          { name: "в среднем", color: FIRM_COLOR, value: firmLine(({ speedup }) => speedup) },
          {
            name: "в лучшей фирме",
            color: NEUTRAL,
            value: firmLine(({ bestSpeedup }) => bestSpeedup),
          },
        ],
        format: twoDigits,
        axisFormat: twoDigits,
        height: SMALL,
        minTop: 1.5,
      }),
      new MonthlyChart(firms, {
        title: "Почему закрылись, за год",
        series: CLOSURES.map((name, i) => ({
          name,
          color: CLOSURE_COLORS[i] ?? NEUTRAL,
          value: closedInYear(i),
        })),
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 5,
      }),
      new MonthlyChart(firms, {
        title: "Чей товар разбирают, мастеров",
        series: [
          { name: "сейчас", color: PALE_COLOR, value: firmLine(({ busy }) => busy) },
          {
            name: "и за три месяца",
            color: FIRM_COLOR,
            value: firmLine(({ steadilyBusy }) => steadilyBusy),
          },
        ],
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 10,
      }),
      new MonthlyChart(firms, {
        title: "Своё дело приносит меньше, чем стоит еда",
        series: [
          { name: "мастеров", color: NEUTRAL, value: firmLine(({ poorMasters }) => poorMasters) },
        ],
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 10,
      }),
      new MonthlyChart(trade, {
        title: "Разброс цен между сёлами",
        series: CARRIED.map((good) => ({
          name: GOODS[good].name,
          color: GOODS[good].color,
          value: tradeLine(({ spread }) => spread[good]),
        })),
        format: percent,
        axisFormat: percent,
        height: SMALL,
        minTop: 0.2,
      }),
      new MonthlyChart(trade, {
        title: "Торговцы",
        series: [
          {
            name: "всего",
            color: PROFESSIONS[GOODS.length]?.color ?? NEUTRAL,
            value: ({ goods }) => goods[GOODS.length]?.workers ?? null,
          },
          { name: "в дороге", color: NEUTRAL, value: tradeLine(({ onRoad }) => onRoad) },
        ],
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 10,
      }),
      new MonthlyChart(trade, {
        title: "Закупки торговцев",
        series: [
          { name: "всех покупок", color: NEUTRAL, value: tradeLine(({ resold }) => resold) },
        ],
        format: smallPercent,
        axisFormat: smallPercent,
        height: SMALL,
        minTop: 0.01,
      }),
      new MonthlyChart(trade, {
        title: "Денег на жителя, монет",
        series: [
          {
            name: "самое богатое село",
            color: WEALTH_COLORS[4] ?? NEUTRAL,
            value: tradeLine(({ richestVillage }) => richestVillage),
          },
          {
            name: "самое бедное",
            color: WEALTH_COLORS[1] ?? NEUTRAL,
            value: tradeLine(({ poorestVillage }) => poorestVillage),
          },
        ],
        format: whole,
        axisFormat: compact,
        height: SMALL,
        minTop: 0,
      }),
      ...perGood(makers, "mainMakers", "мастеров"),
      new MonthlyChart(growth, {
        title: "Средний опыт",
        series: PROFESSIONS.map(({ worker, color }, i) => ({
          name: worker,
          color,
          // Пока в профессии никого нет, нет и опыта.
          value: ({ goods }: Stats) => (goods[i]?.workers ? goods[i].skill : null),
        })),
        format: percent,
        axisFormat: percent,
        height: SMALL,
        minTop: 1,
      }),
      new MonthlyChart(growth, {
        title: "Машины",
        series: PROFESSIONS.flatMap(({ worker, color }, i) =>
          i === SHOWS
            ? []
            : [{ name: worker, color, value: ({ goods }: Stats) => goods[i]?.machines ?? null }],
        ),
        format: whole,
        axisFormat: compact,
        height: SMALL,
        minTop: 10,
      }),
      new MonthlyChart(growth, {
        title: "Самый большой зал",
        series: [
          {
            name: "мест",
            color: GOODS[SHOWS].color,
            value: ({ day, largestHall }) => (day === 0 ? null : largestHall),
          },
          {
            name: "зрителей в день",
            color: NEUTRAL,
            value: ({ day, largestAudience }) => (day === 0 ? null : largestAudience),
          },
        ],
        format: whole,
        axisFormat: whole,
        height: SMALL,
        minTop: 20,
      }),
      new MonthlyChart(phones, {
        title: "Все боты",
        series: [
          {
            name: "с телефоном",
            color: GOODS[PHONES].color,
            value: ({ phoneShare }) => phoneShare,
          },
          { name: "знают о нём", color: NEUTRAL, value: ({ phoneKnownShare }) => phoneKnownShare },
        ],
        format: percent,
        axisFormat: percent,
        height: SMALL,
        minTop: 1,
      }),
      ...(["envy", "ambition", "resolve"] as const).map(
        (trait) =>
          new MonthlyChart(phones, {
            title: TRAITS[trait].name,
            series: ownerSeries(trait),
            format: percent,
            axisFormat: percent,
            height: SMALL,
            minTop: 1,
          }),
      ),
      ...[CLOTHES, PHONES, SHOWS, FURNITURE].flatMap((good) => [
        tierChart(good, "quality"),
        tierChart(good, "price"),
      ]),
      ...[CLOTHES, PHONES, SHOWS, FURNITURE].map(buyerChart),
      homeChart("Размер дома, обычных", "size", 2),
      homeChart("Мебели на бота, штук", "furniture", 10),
      lifeChart("Уровень жизни, закрытых потребностей", "level", twoDigits, 10),
      lifeChart("Какой уровень хотят", "desired", twoDigits, 10),
      lifeChart("Насколько закрыт запас", "reserve", percent, 1),
      lifeChart("Тяжесть болезней", "illness", percent, 0.1),
      ...perGood(prices, "price", "монет"),
      ...spreads,
      ...perGood(output, "output", "единиц"),
      share("Голодают", "ботов", 0.05, ({ day, hungryShare }) => (day === 0 ? null : hungryShare)),
      new MonthlyChart(people, {
        title: "Индекс Джини",
        series: [{ name: "из 1", color: NEUTRAL, value: ({ gini }) => gini }],
        format: twoDigits,
        axisFormat: compact,
        height: SMALL,
        minTop: 0.5,
      }),
      new MonthlyChart(people, {
        title: "Сколько денег тратят за день",
        series: [
          {
            name: "всех денег",
            color: NEUTRAL,
            value: ({ day, turnover }) => (day === 0 ? null : turnover),
          },
        ],
        format: smallPercent,
        axisFormat: smallPercent,
        height: SMALL,
        minTop: 0.001,
      }),
      share("Доля денег у богатых 10%", "всех денег", 0.5, ({ top10Share }) => top10Share),
    ];
    this.traits = new TraitComparison(container);
    this.table = new MonthTable(container);
    this.update([start]);
  }

  /** `history` начинается с начального мира, дальше – по записи на каждый месяц. */
  update(history: Stats[]): void {
    this.history = history;
    this.updateCharts();
    const months = history.slice(1);
    this.traits.update(months);
    this.table.update(months);
  }

  private updateCharts(): void {
    const months = Number(this.period.value);
    const shown = months > 0 ? this.history.slice(-months - 1) : this.history;
    for (const chart of this.charts) chart.update(shown);
  }
}
