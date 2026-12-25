import uPlot from "uplot";
import "uplot/dist/uPlot.min.css";

/** График одного показателя по дням. */
export class LineChart {
  private readonly days: number[] = [];
  private readonly values: number[] = [];
  private readonly plot: uPlot;

  constructor(container: HTMLElement, label: string) {
    const axis = { stroke: "#9aa3ae", grid: { stroke: "#2c323b" } };
    this.plot = new uPlot(
      {
        width: container.clientWidth,
        height: 200,
        scales: { x: { time: false }, y: { range: [0, 1] } },
        axes: [axis, axis],
        series: [{ label: "День" }, { label, stroke: "#ffd166", width: 2 }],
      },
      [this.days, this.values],
      container,
    );
  }

  push(day: number, value: number): void {
    this.days.push(day);
    this.values.push(value);
    this.plot.setData([this.days, this.values]);
  }
}
