import configToml from "../../configs/default.toml?raw";
import { BotCard } from "./card";
import { Dashboard } from "./dashboard";
import { element, legendItem } from "./dom";
import { advance, readBot, readStats, type Stats } from "./economy";
import { formatDate, whole } from "./format";
import { WorldScene } from "./scene";
import "./style.css";
import { findView, PRICE_VIEWS } from "./views";
import init, { Simulation } from "./wasm/economy_wasm.js";

/** Сколько времени кадра отдаётся ядру. Остальное нужно графикам и прокрутке. */
const STEP_BUDGET_MS = 9;
/** После паузы вкладки не догоняем пропущенное время. */
const MAX_FRAME_MS = 100;
/** Чаще перекрашивать кубики незачем: глаз не успевает. */
const WORLD_REFRESH_MS = 100;
const PACE_REFRESH_MS = 1000;

function fail(error: unknown): void {
  console.error(error);
  const message = error instanceof Error ? error.message : String(error);
  element("status").textContent = `Симуляция остановлена: ${message}`;
  element<HTMLButtonElement>("toggle").disabled = true;
}

async function start(): Promise<void> {
  await init();
  const simulation = new Simulation(configToml);
  const history: Stats[] = [readStats(simulation)];
  const population = simulation.botProfessions().length;
  const card = new BotCard(element("bot"), element("facts"), population, (bot) =>
    readBot(simulation, bot),
  );
  const scene = new WorldScene(element("scene"), population, (bot) => card.show(bot));
  const dashboard = new Dashboard(element("charts"), history[0] as Stats);
  const toggle = element<HTMLButtonElement>("toggle");
  const speed = element<HTMLSelectElement>("speed");
  const pace = element("pace");

  const paint = element<HTMLSelectElement>("paint");
  const priceOptions = document.createElement("optgroup");
  priceOptions.label = "по цене в селе";
  priceOptions.append(...PRICE_VIEWS.map(({ key, name }) => new Option(name, key)));
  paint.append(priceOptions);
  let view = findView(paint.value);
  let counts = new Map<string, Text>();

  const showView = () => {
    view = findView(paint.value);
    // Виды с одним именем отличаются только цветом: в легенде это одна строка.
    const items = new Map(view.kinds.map(({ name, color }) => [name, legendItem(name, color)]));
    element("legend").replaceChildren(...[...items.values()].map(({ item }) => item));
    counts = new Map([...items].map(([name, { value }]) => [name, value]));
    element("about").textContent = view.about;
    showWorld();
  };

  const showWorld = () => {
    element("date").textContent = formatDate(simulation.day);
    const bots = view.read(simulation);
    scene.update(bots, view.kinds);
    const totals = new Map<string, number>();
    for (const kind of bots) {
      const name = view.kinds[kind]?.name ?? "";
      totals.set(name, (totals.get(name) ?? 0) + 1);
    }
    for (const [name, text] of counts) text.data = whole(totals.get(name) ?? 0);
    card.update();
  };

  let running = false;
  let previous = 0;
  let owed = 0;
  let shownDay = 0;
  let shownAt = 0;
  let paceDay = 0;
  let paceAt = 0;

  const showPace = (now: number) => {
    if (now - paceAt < PACE_REFRESH_MS) return;
    const actual = ((simulation.day - paceDay) / (now - paceAt)) * 1000;
    // Обещанную скорость повторять незачем, а нехватку мощности показываем честно.
    pace.textContent = actual < Number(speed.value) * 0.8 ? `${whole(actual)} дней/с` : "";
    paceDay = simulation.day;
    paceAt = now;
  };

  const resetPace = () => {
    owed = 0;
    paceDay = simulation.day;
    paceAt = performance.now();
    pace.textContent = "";
  };

  const frame = (now: number) => {
    if (!running) return;
    try {
      // Первый кадр бывает не позже нажатия кнопки, а 0 * Infinity – это NaN, и мир встал бы навсегда.
      if (now > previous) {
        owed += (Math.min(now - previous, MAX_FRAME_MS) / 1000) * Number(speed.value);
        previous = now;
      }
      const months = history.length;
      const days = Math.floor(owed);
      if (days > 0) {
        const lived = advance(simulation, days, STEP_BUDGET_MS, (stats) => history.push(stats));
        // Не успели – долг не копим, иначе после снижения скорости мир ещё долго бежал бы.
        owed = lived < days ? 0 : owed - lived;
      }
      if (history.length > months) dashboard.update(history);
      if (simulation.day !== shownDay && now - shownAt >= WORLD_REFRESH_MS) {
        shownDay = simulation.day;
        shownAt = now;
        showWorld();
      }
      showPace(now);
      requestAnimationFrame(frame);
    } catch (error) {
      // Нарушена проверка денег или товаров: останавливаемся и показываем причину.
      running = false;
      fail(error);
    }
  };

  toggle.addEventListener("click", () => {
    running = !running;
    toggle.textContent = running ? "Пауза" : "Продолжить";
    resetPace();
    if (running) {
      previous = performance.now();
      requestAnimationFrame(frame);
    } else {
      showWorld();
    }
  });
  speed.addEventListener("change", resetPace);
  paint.addEventListener("change", showView);

  showView();
  toggle.disabled = false;
}

start().catch(fail);
