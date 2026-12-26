import { create, section } from "./dom";
import { type GroupSummary, type Stats, summarizeGroups, TRAITS, type Trait } from "./economy";
import { oneDigit, percent, price, whole } from "./format";

const METRICS: {
  title: string;
  value: (group: GroupSummary) => number;
  format: (value: number) => string;
}[] = [
  {
    title: "Доход в день, монет (в среднем за последний год)",
    value: (group) => group.income,
    format: price,
  },
  { title: "Денег у бота сейчас, монет", value: (group) => group.money, format: whole },
  {
    title: "Удовлетворённость едой и одеждой (в среднем за последний год)",
    value: (group) => group.satisfaction,
    format: percent,
  },
  {
    title: "Уровень жизни сейчас, закрытых потребностей из 10",
    value: (group) => group.level,
    format: oneDigit,
  },
  { title: "Есть телефон сейчас", value: (group) => group.phoneShare, format: percent },
  {
    title: "Смен профессии на 100 ботов с начала",
    value: (group) => group.changesPer100,
    format: oneDigit,
  },
];

const GROUPS = [0, 1, 2, 3, 4];

/** Опыт «кому живётся лучше»: пять групп ботов с разной силой одной черты характера. */
export class TraitComparison {
  private readonly select = create("select");
  private readonly about = create("p", "hint");
  private readonly rows: { name: HTMLElement; bar: HTMLElement; value: HTMLElement }[][];
  private months: Stats[] = [];

  constructor(container: HTMLElement) {
    const { root, grid } = section(
      "Какой характер помогает жить?",
      "Характер раздаётся случайно, не глядя на талант и деньги. В скобках – сколько ботов в группе. " +
        "Небольшая разница между группами может быть случайностью, особенно в маленьких группах: " +
        "один прогон ничего не доказывает.",
    );
    const label = create("label", "period", "Сравнить по черте ");
    for (const [trait, { name }] of Object.entries(TRAITS)) {
      this.select.append(new Option(name.toLowerCase(), trait));
    }
    this.select.addEventListener("change", () => this.show());
    label.append(this.select);
    grid.before(label, this.about);
    grid.classList.add("wide");
    this.rows = METRICS.map(({ title }) => {
      const figure = create("figure", "chart");
      const list = create("ul", "bars");
      const rows = GROUPS.map(() => {
        const item = create("li");
        const track = create("span", "track");
        const name = create("span");
        const bar = create("span", "bar");
        const value = create("strong", "", "–");
        track.append(bar);
        item.append(name, track, value);
        list.append(item);
        return { name, bar, value };
      });
      const caption = create("figcaption");
      caption.append(create("h3", "", title));
      figure.append(caption, list);
      grid.append(figure);
      return rows;
    });
    container.append(root);
    this.show();
  }

  update(months: Stats[]): void {
    this.months = months;
    this.show();
  }

  private show(): void {
    const trait = this.select.value as Trait;
    this.about.textContent = TRAITS[trait].hint;
    const groups = this.months.length > 0 ? summarizeGroups(this.months, trait) : [];
    METRICS.forEach(({ value, format }, metric) => {
      const max = Math.max(0, ...groups.map(value));
      this.rows[metric]?.forEach((row, i) => {
        const group = groups[i];
        const name = TRAITS[trait].groups[i] ?? "";
        row.name.textContent = group ? `${name} (${group.bots})` : name;
        const number = group ? value(group) : 0;
        // Доход может быть и отрицательным: износ инструментов дороже выручки.
        row.bar.style.width = `${max > 0 ? Math.max(number / max, 0) * 100 : 0}%`;
        row.value.textContent = group ? format(number) : "–";
      });
    });
  }
}
