import { create } from "./dom";
import { type Bot, GOODS, PROFESSIONS, TRAITS, type Trait } from "./economy";
import { oneDigit, percent, price, twoDigits, whole } from "./format";

const RISK = ["очень осторожный", "осторожный", "средняя", "рисковый", "очень рисковый"];

/** Где бот сейчас. Сёла на экране считаем с единицы. */
function describePlace({ homeVillage, village, cart }: Bot): string {
  if (cart && cart.heading !== null) {
    return `едет в село ${cart.heading + 1}, осталось дней: ${whole(cart.daysLeft)}`;
  }
  return village === homeVillage ? "дома" : `в селе ${village + 1}`;
}

function describeCargo({ cart }: Bot): string {
  if (!cart || cart.cargo === null) return "пусто";
  return `${GOODS[cart.cargo]?.name.toLowerCase()}, ${oneDigit(cart.units)} шт.`;
}

/** Работа по найму, своя фирма или поиск работы. */
function describeJob({ employer, wage, jobless, firm }: Bot): [string, string][] {
  if (jobless) return [["Работа", "ищет, своего дела нет"]];
  if (employer !== null) {
    return [
      ["Работает у бота №", String(employer + 1)],
      ["Зарплата, монет в день", price(wage)],
    ];
  }
  if (!firm) return [];
  return [
    ["Работников", `${whole(firm.workers)}${firm.hasVacancy ? ", ищет ещё" : ""}`],
    ["Продаёт сейчас, в день", twoDigits(firm.sales)],
    ["Продаёт в среднем за три месяца", twoDigits(firm.steadySales)],
    ["Может сделать, в день", twoDigits(firm.output)],
    ["Вместе каждый успевает больше, раз", twoDigits(firm.speedup)],
    ["Ставка за силу 1, монет в день", price(firm.wage)],
    ["Платит всем, монет в день", price(firm.payroll)],
    ["Работники вместе приносят, монет в день", price(firm.contribution)],
    ["На счёте фирмы, монет", price(firm.money)],
  ];
}

/** Что написать в карточке: название и значение. */
export function describeBot(bot: Bot): [string, string][] {
  const worker = PROFESSIONS[bot.profession]?.name ?? "–";
  // Слабая черта – первая группа, сильная – последняя.
  const word = (value: number, groups: readonly string[]) =>
    groups[Math.min(Math.floor(value * groups.length), groups.length - 1)] ?? "–";
  const trait = (name: Trait) => word(bot.traits[name], TRAITS[name].groups);
  return [
    [bot.training ? "Учится делу" : bot.jobless ? "Прежнее дело" : "Дело", worker],
    ...describeJob(bot),
    ["Село", whole(bot.homeVillage + 1)],
    ...(bot.cart || bot.village !== bot.homeVillage
      ? ([
          ["Где сейчас", describePlace(bot)],
          ["В повозке", describeCargo(bot)],
        ] as [string, string][])
      : []),
    ["Опыт", percent(bot.skill)],
    ["Машин", whole(bot.machines)],
    ["Менял дело, раз", whole(bot.careerChanges)],
    ["Денег, монет", price(bot.money)],
    ["Доход, монет в день", price(bot.income)],
    ["Здоровье", bot.illness > 0 ? `болеет, тяжесть ${percent(bot.illness)}` : "здоров"],
    [
      "Запас, на сколько месяцев",
      bot.reserveMonths === null ? "ещё не тратил" : oneDigit(bot.reserveMonths),
    ],
    ["Уровень жизни", oneDigit(bot.level)],
    ["Личный потолок", oneDigit(bot.ceiling)],
    ["Хочет, глядя на знакомых", oneDigit(bot.desired)],
    ["Дом, обычных", twoDigits(bot.home)],
    [
      "Мебель",
      bot.furnitureQuality === null
        ? "нет"
        : `${oneDigit(bot.furniture)} шт., качество ${oneDigit(bot.furnitureQuality)}`,
    ],
    ["Телефон", bot.phone === null ? "нет" : `качество ${oneDigit(bot.phone)}`],
    // Потолок уже показан числом.
    ...(Object.keys(TRAITS) as Trait[])
      .filter((name) => name !== "ceiling")
      .map((name): [string, string] => [TRAITS[name].name, trait(name).toLowerCase()]),
    ["Склонность к риску", word(bot.risk, RISK)],
  ];
}

/** Показывает одного бота: его выбирают нажатием на кубик или по номеру. */
export class BotCard {
  private bot: number | null = null;

  constructor(
    private readonly input: HTMLInputElement,
    private readonly facts: HTMLElement,
    private readonly population: number,
    private readonly read: (bot: number) => Bot,
  ) {
    input.max = String(population);
    input.addEventListener("input", () => this.select(input.valueAsNumber - 1));
  }

  /** Номер с нуля, как в ядре. На экране счёт идёт с единицы. */
  show(bot: number): void {
    this.input.value = String(bot + 1);
    this.select(bot);
  }

  update(): void {
    const rows = this.bot === null ? [] : describeBot(this.read(this.bot));
    this.facts.replaceChildren(
      ...rows.map(([name, value]) => {
        const row = create("div");
        row.append(create("dt", "", name), create("dd", "", value));
        return row;
      }),
    );
  }

  private select(bot: number): void {
    this.bot = Number.isInteger(bot) && bot >= 0 && bot < this.population ? bot : null;
    this.update();
  }
}
