export function element<T extends HTMLElement>(id: string): T {
  const found = document.getElementById(id);
  if (!found) throw new Error(`Нет элемента #${id}`);
  return found as T;
}

export function create<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className = "",
  text = "",
): HTMLElementTagNameMap[K] {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text) node.textContent = text;
  return node;
}

/** Цветная метка, название и меняющееся значение. С `unit` вместо названия: «1,78 монет». */
export function legendItem(
  name: string,
  color: string,
  unit = false,
): { item: HTMLLIElement; value: Text } {
  const item = create("li");
  const swatch = create("span", "swatch");
  swatch.style.background = color;
  const strong = create("strong");
  const value = document.createTextNode("–");
  strong.append(value);
  item.append(swatch, ...(unit ? [strong, ` ${name}`] : [`${name} `, strong]));
  return { item, value };
}

export function section(title: string, hint: string): { root: HTMLElement; grid: HTMLElement } {
  const root = create("section");
  const grid = create("div", "grid");
  root.append(create("h2", "", title), create("p", "hint", hint), grid);
  return { root, grid };
}
