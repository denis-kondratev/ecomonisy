import { create, section } from "./dom";
import { type GroupSummary, RESOLVE_GROUPS, type Stats, summarizeGroups } from "./economy";
import { oneDigit, percent, twoDigits, whole } from "./format";

const METRICS: {
  title: string;
  value: (group: GroupSummary) => number;
  format: (value: number) => string;
}[] = [
  {
    title: "Доход в день, монет (в среднем за последний год)",
    value: (group) => group.income,
    format: twoDigits,
  },
  { title: "Денег у бота сейчас, монет", value: (group) => group.money, format: whole },
  {
    title: "Удовлетворённость едой и одеждой (в среднем за последний год)",
    value: (group) => group.satisfaction,
    format: percent,
  },
  {
    title: "Смен профессии на 100 ботов с начала",
    value: (group) => group.changesPer100,
    format: oneDigit,
  },
];

/** Опыт «помогает ли решимость»: пять групп ботов рядом по каждому показателю. */
export class ResolveComparison {
  private readonly rows: { bar: HTMLElement; value: HTMLElement }[][];

  constructor(container: HTMLElement) {
    const { root, grid } = section(
      "Помогает ли решимость?",
      "Решимость – готовность бота сменить профессию, когда дела идут плохо. Она раздаётся случайно, " +
        "не глядя на талант и деньги. Небольшая разница между группами может быть случайностью: " +
        "один прогон ничего не доказывает.",
    );
    grid.classList.add("wide");
    this.rows = METRICS.map(({ title }) => {
      const figure = create("figure", "chart");
      const list = create("ul", "bars");
      const rows = RESOLVE_GROUPS.map((name) => {
        const item = create("li");
        const track = create("span", "track");
        const bar = create("span", "bar");
        const value = create("strong", "", "–");
        track.append(bar);
        item.append(create("span", "", name), track, value);
        list.append(item);
        return { bar, value };
      });
      const caption = create("figcaption");
      caption.append(create("h3", "", title));
      figure.append(caption, list);
      grid.append(figure);
      return rows;
    });
    container.append(root);
  }

  update(months: Stats[]): void {
    if (months.length === 0) return;
    const groups = summarizeGroups(months);
    METRICS.forEach(({ value, format }, metric) => {
      const values = groups.map(value);
      const max = Math.max(...values);
      this.rows[metric]?.forEach((row, i) => {
        const number = values[i] ?? 0;
        row.bar.style.width = `${max > 0 ? (number / max) * 100 : 0}%`;
        row.value.textContent = format(number);
      });
    });
  }
}
