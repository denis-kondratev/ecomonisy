#!/usr/bin/env python3
"""Чувствительность настроек и опыт с решимостью (шаг 7 плана этапа 1).

  cargo build --release -p economy-runner
  python3 scripts/calibrate.py run --out out/calibration        # все варианты, можно прервать и продолжить
  python3 scripts/calibrate.py run --out out/calibration --only consumption.wardrobe,switches --seconds 50
  python3 scripts/calibrate.py table --out out/calibration      # сводка в Markdown
  python3 scripts/calibrate.py resolve --out out/calibration    # пять групп решимости, вариант base

Критерии считает сам `economy --check`. Здесь к ним добавлены абсолютные показатели: критерии сравнивают
цены со 2-м годом и не заметят мир, который рухнул раньше. Пометки в таблице – подсказки, а не критерии.
Нужен Python 3.11 или новее, сторонних пакетов нет.
"""

import argparse
import csv
import hashlib
import math
import re
import statistics
import subprocess
import sys
import time
import tomllib
from copy import deepcopy
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
GOODS = ("food", "clothes", "tools")
GROUPS = range(1, 6)
YEAR = 360
WARMUP = YEAR
SEEDS = 20
# Двойное значение вышло бы за допустимые границы, поэтому берём верхнюю.
MAX_ONE = {
    "needs.initial", "needs.hunger_threshold", "needs.threshold", "needs.order",
    "production.labor_exponent", "production.hungry_productivity",
}  # fmt: skip
# Квантиль Стьюдента 0,975 для 19 степеней свободы.
T95 = 2.093


def leaves(table, prefix=""):
    for key, value in table.items():
        if isinstance(value, dict):
            yield from leaves(value, f"{prefix}{key}.")
        else:
            yield f"{prefix}{key}", value


def changed(config, changes):
    config = deepcopy(config)
    for path, value in changes.items():
        *parents, last = path.split(".")
        table = config
        for key in parents:
            table = table[key]
        if last not in table:
            sys.exit(f"нет настройки {path}")
        table[last] = type(table[last])(value)
    return config


def to_toml(table, prefix=""):
    plain = [(k, v) for k, v in table.items() if not isinstance(v, dict)]
    lines = [f"[{prefix[:-1]}]"] if prefix else []
    for key, value in plain:
        lines.append(f"{key} = {str(value).lower() if isinstance(value, bool) else value}")
    for key, value in table.items():
        if isinstance(value, dict):
            lines.append(to_toml(value, f"{prefix}{key}."))
    return "\n".join(lines)


def variants(config):
    """Имя варианта и отличия от настроек по умолчанию."""
    yield "base", {}
    for path, value in leaves(config):
        if path in ("seed", "population") or path.endswith((".inputs", ".initial_share")):
            continue
        if isinstance(value, bool):
            yield f"{path}=off", {path: False}
            continue
        yield f"{path}_x0.5", {path: value * 0.5}
        high = 1.0 if path in MAX_ONE else value * 2
        if path == "market.hungry_food_share":
            # Вместе с долей на одежду больше 1 – бот потратил бы больше, чем имеет.
            high = 1.0 - config["market"]["clothes_share"]
        yield f"{path}_{'x2' if high == value * 2 else 'max'}", {path: high}
    # Сумма долей профессий равна 1, поэтому разницу отдаём портным.
    shares = {good: config["goods"][good]["initial_share"] for good in GOODS}
    for good in ("food", "tools"):
        for factor in (0.5, 2):
            share = shares[good] * factor
            clothes = round(shares["clothes"] + shares[good] - share, 9)
            if clothes >= 0:
                name = f"goods.{good}.initial_share"
                yield f"{name}_x{factor}", {name: share, "goods.clothes.initial_share": clothes}


def command_run(args, config):
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    stamp_file = out / "stamp.txt"
    stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes()).hexdigest()
    if stamp_file.exists() and stamp_file.read_text() != stamp:
        sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
    stamp_file.write_text(stamp)
    only = args.only.split(",") if args.only else None
    todo = [
        (name, changes)
        for name, changes in variants(config)
        if not (out / f"{name}.txt").exists() and (not only or any(part in name for part in only))
    ]
    started = time.monotonic()
    for done, (name, changes) in enumerate(todo):
        if args.seconds and time.monotonic() - started > args.seconds:
            print(f"Осталось вариантов: {len(todo) - done}, повторите команду")
            return
        path = out / f"{name}.toml"
        path.write_text(to_toml(changed(config, changes)))
        command = [args.binary, "--check", "--config", path, "--csv", out / f"{name}.csv"]
        result = subprocess.run(command, capture_output=True, text=True)
        text = result.stdout + result.stderr
        (out / f"{name}.txt").write_text(text)
        print(f"{name}: не выполнены {failed(text) or 'нет'}", flush=True)


def failed(text):
    if "Выполнено" not in text:
        return "запуск: " + (text.strip().splitlines() or ["пусто"])[-1]
    return ", ".join(re.findall(r"^НЕТ\s+(\d)\.", text, re.M))


def read(path):
    with open(path) as file:
        return [{key: float(value) for key, value in row.items()} for row in csv.DictReader(file)]


def mean(values):
    return statistics.fmean(values)


def measured(text, number):
    match = re.search(rf"^\S+\s+{number}\..*: (.*) \(порог", text, re.M)
    return re.sub(r"(\w+), seed (\d+)", r"\1", match[1]) if match else "–"


def summary(config, rows):
    """Абсолютные показатели: средние по seed, цены – к стартовым."""
    supply = mean([r["money_supply"] for r in rows])
    last = max(r["day"] for r in rows)
    year = lambda number: [r for r in rows if (number - 1) * YEAR < r["day"] <= number * YEAR]
    final, second = year(last // YEAR), year(2)
    result = {"peak": [], "end": [], "drift": []}
    for good in GOODS:
        column = f"{good}_price"
        initial = config["goods"][good]["initial_price"]
        months = {r["day"] for r in year(1) if r["day"] > 0}
        peak = max(mean([r[column] for r in rows if r["day"] == day]) for day in months)
        result["peak"].append(peak / initial)
        result["end"].append(mean([r[column] for r in final]) / initial)
        by_seed = [
            mean([r[column] for r in final if r["seed"] == seed])
            / mean([r[column] for r in second if r["seed"] == seed])
            for seed in {r["seed"] for r in rows}
        ]
        result["drift"].append(statistics.median(by_seed))
    spending = [r["clothes_price"] * r["clothes_sales"] / 30 / supply for r in final]
    result["clothes_spending"] = mean(spending)
    result["gini"] = mean([r["money_gini"] for r in final])
    result["hungry"] = mean([r["hungry_share"] for r in rows if r["day"] > WARMUP])
    result["output"] = [mean([r[f"{good}_output"] for r in final]) for good in GOODS]
    return result


def notes(item):
    found = []
    if min(item["end"]) < 0.05:
        found.append("цены рухнули")
    elif min(item["drift"]) < 0.7 or max(item["drift"]) > 1.4:
        found.append("цены дрейфуют")
    return ", ".join(found)


def command_table(args, config):
    print("Цены – еда / одежда / инструменты. Пик и 10-й год – к стартовой цене, дрейф – 10-й год ко 2-му.\n")
    print(
        "| Вариант | Не выполнены | Продажи, мин. | Цена к 2-му году | Голодных | Пик 1-го года "
        "| 10-й год | Дрейф | На одежду, % денег в день | Джини | Выпуск в месяц | Пометка |"
    )
    print("|" + "---|" * 12)
    base = None
    slashed = lambda values, form: " / ".join(format(value, form) for value in values)
    for name, changes in variants(config):
        report = args.out / f"{name}.txt"
        if not report.exists():
            continue
        text = report.read_text()
        rows = read(args.out / f"{name}.csv") if (args.out / f"{name}.csv").exists() else []
        if not rows:
            print(f"| `{name}` | {failed(text)} |" + " – |" * 9 + " нет данных |")
            continue
        item = summary(changed(config, changes), rows)
        base = base or item["output"]
        output = " / ".join(f"{value / start:.0%}" for value, start in zip(item["output"], base))
        print(
            f"| `{name}` | {failed(text) or '–'} | {measured(text, 2)} | {measured(text, 3)} "
            f"| {item['hungry']:.2%} | {slashed(item['peak'], '.1f')} | {slashed(item['end'], '.2f')} "
            f"| {slashed(item['drift'], '.2f')} | {item['clothes_spending']:.2%} | {item['gini']:.2f} "
            f"| {output} | {notes(item)} |"
        )


def interval(values):
    """Среднее, половина 95% интервала и число seed с положительной разницей."""
    if len(values) != SEEDS:
        sys.exit(f"нужны {SEEDS} seed, есть {len(values)}")
    error = statistics.stdev(values) / math.sqrt(len(values))
    return mean(values), T95 * error, sum(value > 0 for value in values)


def command_resolve(args, _config):
    rows = [r for r in read(args.out / f"{args.variant}.csv") if r["day"] > WARMUP]
    seeds = sorted({r["seed"] for r in rows})
    metrics = {
        "Деньги": ("money", 1, 0),
        "Доход в день": ("income", 1, 1),
        "Удовлетворённость": ("satisfaction", 1, 4),
        "Переходов на бота в год": ("career_changes", 12, 3),
    }
    # Сравнения внутри одного seed: общий для групп шум мира вычитается.
    # «Середина лучше всех», только если группа 3 обгоняет и 1, и 5: обгон одной первой – это насыщение.
    contrasts = {
        "5 − 1": (-1, 0, 0, 0, 1),
        "3 − 1": (-1, 0, 1, 0, 0),
        "5 − 3": (0, 0, -1, 0, 1),
        "3 − 2": (0, -1, 1, 0, 0),
        "3 − 4": (0, 0, 1, -1, 0),
    }
    for title, (column, scale, digits) in metrics.items():
        table = []
        for seed in seeds:
            own = [r for r in rows if r["seed"] == seed]
            values = []
            for group in GROUPS:
                bots = 1 if column != "career_changes" else own[0][f"resolve{group}_bots"]
                values.append(mean([r[f"resolve{group}_{column}"] for r in own]) * scale / bots)
            table.append(values)
        print(f"\n### {title}\n\n| Группа 1 | 2 | 3 | 4 | 5 |\n|---|---|---|---|---|")
        print("| " + " | ".join(f"{mean(column):.{digits}f}" for column in zip(*table)) + " |")
        best = [values.index(max(values)) + 1 for values in table]
        print("\nЛучшая группа, число seed: " + ", ".join(f"{g} – {best.count(g)}" for g in GROUPS))
        print("\n| Разница | Среднее | 95% интервал | Больше нуля |\n|---|---|---|---|")
        for name, weights in contrasts.items():
            values = [sum(w * v for w, v in zip(weights, row)) for row in table]
            center, half, positive = interval(values)
            print(
                f"| {name} | {center:+.{digits}f} | от {center - half:+.{digits}f} "
                f"до {center + half:+.{digits}f} | {positive} из {len(values)} |"
            )


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("run", "table", "resolve"))
    parser.add_argument("--out", type=Path, default=ROOT / "out/calibration", help="папка результатов")
    parser.add_argument("--config", type=Path, default=ROOT / "configs/default.toml")
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/economy")
    parser.add_argument("--only", help="части имён вариантов через запятую")
    parser.add_argument("--seconds", type=float, help="не начинать новый вариант позже этого времени")
    parser.add_argument("--variant", default="base", help="какой вариант разбирать в resolve")
    args = parser.parse_args()
    config = tomllib.loads(args.config.read_text())
    {"run": command_run, "table": command_table, "resolve": command_resolve}[args.command](args, config)


if __name__ == "__main__":
    main()
