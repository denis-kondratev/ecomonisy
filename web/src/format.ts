import { DAYS_PER_MONTH, MONTHS_PER_YEAR } from "./economy";

/** Дней прожито `day`: день 1 – первый день первого месяца первого года. */
export function formatDate(day: number): string {
  if (day === 0) return "Начало: ещё не прошло ни дня";
  return `${formatMonth(day)}, день ${((day - 1) % DAYS_PER_MONTH) + 1}`;
}

export function formatMonth(day: number): string {
  if (day === 0) return "Начало";
  const month = Math.floor((day - 1) / DAYS_PER_MONTH);
  return `Год ${Math.floor(month / MONTHS_PER_YEAR) + 1}, месяц ${(month % MONTHS_PER_YEAR) + 1}`;
}

const formatter = (options: Intl.NumberFormatOptions) => {
  const format = new Intl.NumberFormat("ru", options);
  return (value: number) => format.format(value);
};

export const whole = formatter({ maximumFractionDigits: 0 });
export const oneDigit = formatter({ minimumFractionDigits: 1, maximumFractionDigits: 1 });
export const twoDigits = formatter({ minimumFractionDigits: 2, maximumFractionDigits: 2 });
export const percent = formatter({ style: "percent", maximumFractionDigits: 1 });
/** Для осей: 30 000 → «30 тыс.». */
export const compact = formatter({ notation: "compact", maximumFractionDigits: 1 });
const small = formatter({ maximumSignificantDigits: 2 });
/** Цены падают в тысячи раз: у мелких важны первые цифры, а не сотые доли монеты. */
export const price = (value: number) => (Math.abs(value) < 0.1 ? small(value) : twoDigits(value));
export const priceAxis = (value: number) => (Math.abs(value) < 1 ? small(value) : compact(value));
/** Для малых долей: 0,12% от 0,06% надо отличать. */
export const smallPercent = formatter({ style: "percent", maximumFractionDigits: 2 });
