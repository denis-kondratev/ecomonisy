import configToml from "../../configs/default.toml?raw";
import { LineChart } from "./chart";
import { WorldScene } from "./scene";
import "./style.css";
import init, { Simulation } from "./wasm/economy_wasm.js";

const DAYS_PER_MONTH = 30;
const MINOR_UNITS = 100;

function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Нет элемента #${id}`);
  return found as T;
}

const status = element("status");

function fail(error: unknown): void {
  console.error(error);
  status.textContent = error instanceof Error ? error.message : String(error);
}

async function start(): Promise<void> {
  await init();
  const simulation = new Simulation(configToml);
  const scene = new WorldScene(element("scene"), simulation.botMoney().length);
  const chart = new LineChart(element("chart"), "Джини");
  const toggle = element<HTMLButtonElement>("toggle");
  const speed = element<HTMLSelectElement>("speed");
  let running = false;

  const show = () => {
    element("day").textContent = simulation.day.toLocaleString("ru");
    element("money").textContent = (simulation.moneySupply / MINOR_UNITS).toLocaleString("ru");
    element("gini").textContent = simulation.moneyGini.toFixed(3);
    scene.update(simulation.botMoney());
  };

  const advance = (days: number) => {
    // До границы месяца, чтобы график на любой скорости получал одни и те же точки.
    let left = days;
    while (left > 0) {
      const chunk = Math.min(left, DAYS_PER_MONTH - (simulation.day % DAYS_PER_MONTH));
      simulation.step(chunk);
      left -= chunk;
      if (simulation.day % DAYS_PER_MONTH === 0) chart.push(simulation.day, simulation.moneyGini);
    }
    show();
  };

  toggle.addEventListener("click", () => {
    running = !running;
    toggle.textContent = running ? "Пауза" : "Запустить";
  });

  chart.push(0, simulation.moneyGini);
  show();

  const frame = () => {
    try {
      if (running) advance(Number(speed.value));
      scene.render();
      requestAnimationFrame(frame);
    } catch (error) {
      // Нарушена денежная проверка: останавливаемся и показываем причину.
      fail(error);
    }
  };
  frame();
}

start().catch(fail);
