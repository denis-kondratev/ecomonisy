import uPlot from "uplot";
import "uplot/dist/uPlot.min.css";
import { create, legendItem } from "./dom";
import { DAYS_PER_MONTH, MONTHS_PER_YEAR, type Stats } from "./economy";
import { formatMonth } from "./format";

const INK = "#9aa3ae";
const GRID = "#2c323b";
/** Короче этого ось времени не бывает, иначе в начале график скачет. */
const MIN_MONTHS = 12;

export interface Series {
  /** Название линии, а если она на графике одна – единица измерения. */
  name: string;
  color: string;
  /** Вспомогательная линия. */
  thin?: boolean;
  /** `null` – в начальном мире показателя ещё нет. */
  value: (stats: Stats) => number | null;
}

export interface ChartOptions {
  title: string;
  series: Series[];
  format: (value: number) => string;
  axisFormat: (value: number) => string;
  height: number;
  /** Верх шкалы, пока значения его не превысят. Низ – ноль, если шкала не подогнана под данные. */
  minTop: number;
  /** Подогнать шкалу под данные: для разброса, который от нуля не разглядеть. */
  fit?: boolean;
  /** Закрасить промежуток между первой и последней линиями. */
  bandFill?: string;
}

/** График по месяцам. Под курсором все графики показывают значения одного и того же месяца. */
export class MonthlyChart {
  private readonly root = create("figure", "chart");
  private readonly month = create("span", "month");
  private readonly readouts: Text[] = [];
  private readonly plot: uPlot;
  private history: readonly Stats[] = [];

  constructor(
    container: HTMLElement,
    private readonly options: ChartOptions,
  ) {
    const caption = create("figcaption");
    const heading = create("div", "heading");
    heading.append(create("h3", "", options.title), this.month);
    const legend = create("ul", "legend");
    for (const { name, color } of options.series) {
      const { item, value } = legendItem(name, color, options.series.length === 1);
      this.readouts.push(value);
      legend.append(item);
    }
    caption.append(heading, legend);
    const canvas = create("div");
    this.root.append(caption, canvas);
    container.append(this.root);

    const axis = {
      stroke: INK,
      font: "11px system-ui, sans-serif",
      grid: { stroke: GRID, width: 1 },
      ticks: { show: false },
    };
    this.plot = new uPlot(
      {
        width: Math.max(canvas.clientWidth, 100),
        height: options.height,
        legend: { show: false },
        padding: [8, 12, 0, 0],
        cursor: {
          y: false,
          drag: { x: false, y: false },
          sync: { key: "months", scales: ["x", null] },
        },
        scales: {
          x: { time: false, range: () => this.monthRange() },
          y: {
            range: (_, min, max) =>
              options.fit && min != null && max != null
                ? [min * 0.97, max * 1.03]
                : [0, Math.max((max ?? 0) * 1.1, options.minTop) || 1],
          },
        },
        axes: [
          {
            ...axis,
            size: 26,
            space: 48,
            incrs: [3, 6, 12, 24, 60, 120, 240, 600, 1200],
            values: (_, ticks) => ticks.map(formatAge),
          },
          {
            ...axis,
            size: 52,
            space: 32,
            values: (_, ticks) => ticks.map((tick) => options.axisFormat(tick)),
          },
        ],
        series: [
          {},
          ...options.series.map(({ name, color, thin }) => ({
            label: name,
            stroke: color,
            width: thin ? 1 : 2,
            points: { show: false },
          })),
        ],
        ...(options.bandFill && {
          bands: [{ series: [1, options.series.length], fill: options.bandFill }],
        }),
        hooks: { setCursor: [() => this.showReadout()] },
      },
      [[], ...options.series.map(() => [])],
      canvas,
    );
    new ResizeObserver(() => {
      if (canvas.clientWidth > 0) {
        this.plot.setSize({ width: canvas.clientWidth, height: options.height });
      }
    }).observe(canvas);
  }

  update(history: readonly Stats[]): void {
    this.history = history;
    this.plot.setData([
      history.map(({ day }) => day / DAYS_PER_MONTH),
      ...this.options.series.map(({ value }) => history.map(value)),
    ]);
    this.showReadout();
  }

  private monthRange(): [number, number] {
    const month = (stats?: Stats) => (stats?.day ?? 0) / DAYS_PER_MONTH;
    const first = month(this.history[0]);
    return [first, Math.max(month(this.history.at(-1)), first + MIN_MONTHS)];
  }

  private showReadout(): void {
    const hovered = this.plot?.cursor.idx ?? null;
    const stats = this.history[hovered ?? this.history.length - 1];
    if (!stats) return;
    this.month.textContent = hovered === null ? "" : formatMonth(stats.day);
    this.options.series.forEach(({ value }, i) => {
      const number = value(stats);
      const readout = this.readouts[i];
      if (readout) readout.data = number === null ? "–" : this.options.format(number);
    });
  }
}

function formatAge(months: number): string {
  if (months === 0) return "0";
  if (months % MONTHS_PER_YEAR === 0) return `${months / MONTHS_PER_YEAR} г.`;
  // «87 мес.» никому не понятно: после первого года подписаны только целые годы.
  return months < MONTHS_PER_YEAR ? `${months} мес.` : "";
}
