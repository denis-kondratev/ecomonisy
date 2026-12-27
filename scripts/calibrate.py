#!/usr/bin/env python3
"""Чувствительность настроек, сравнение правил цены, опыты с характером и модой на телефон.

  cargo build --release -p economy-runner
  python3 scripts/calibrate.py run --out out/calibration        # все варианты, можно прервать и продолжить
  python3 scripts/calibrate.py run --out out/calibration --only wardrobe,market.,switches --seconds 50
  python3 scripts/calibrate.py table --out out/calibration      # сводка в Markdown
  python3 scripts/calibrate.py compare --out out/calibration    # старые и новые цены, два старта
  python3 scripts/calibrate.py traits --out out/calibration     # группы решимости и амбициозности, вариант base
  python3 scripts/calibrate.py ambition --out out/calibration   # тяга амбициозных к выгоде: 0, половина, база, двойная
  python3 scripts/calibrate.py movers --out out/calibration     # кто первым бросил фермерство, первые 2 года

Мода на телефон (план этапа 2а), всё одной командой:
  python3 scripts/calibrate.py trends --out out/trends          # прогоняет недостающие миры и печатает таблицы
  python3 scripts/calibrate.py trends --out out/trends-201 --seed 201   # то же на других 20 seed
  python3 scripts/calibrate.py neighbours --out out/trends      # после trends: видно ли моду на карте другими мерами
  python3 scripts/calibrate.py rework --out out/rework          # голод мастеров и новость от знакомых

Развитие мастеров (план этапа 2б), тоже одной командой:
  python3 scripts/calibrate.py growth --out out/growth          # шесть миров, около 10 минут
  python3 scripts/calibrate.py growth --out out/growth-401 --seed 401   # то же на других 20 seed

Качество (план этапа 2в), тоже одной командой:
  python3 scripts/calibrate.py quality --out out/quality        # десять миров, около 4 минут
  python3 scripts/calibrate.py quality --out out/quality-601 --seed 601   # то же на других 20 seed

Почему деньги скапливаются (план этапа 2в.1), тоже одной командой:
  python3 scripts/calibrate.py money --out out/money            # десять миров по 10 лет и четыре по 30, около 8 минут
  python3 scripts/calibrate.py money --out out/money-801 --seed 801   # то же на других 20 seed

Дом и мебель (план этапа 2д.1), тоже одной командой:
  python3 scripts/calibrate.py home --out out/home              # десять миров по 10 лет и пять по 30, около 10 минут
  python3 scripts/calibrate.py home --out out/home-901 --seed 901   # то же на других 20 seed

Врач, учитель, запас и личный потолок (план этапа 2д.2), тоже одной командой:
  python3 scripts/calibrate.py care --out out/care              # семь миров по 30 лет и шесть по 10, около 10 минут
  python3 scripts/calibrate.py care --out out/care-1001 --seed 1001   # то же на других 20 seed

Расстояния и торговцы (план этапа 2г), тоже одной командой:
  python3 scripts/calibrate.py trade --out out/trade            # восемь миров по 30 лет и шесть по 10, около 17 минут
  python3 scripts/calibrate.py trade --out out/trade-1301 --seed 1301   # то же на других 20 seed

Фирмы и наём (план этапа 3а), тоже одной командой:
  python3 scripts/calibrate.py firms --out out/firms            # шесть миров по 30 лет и шесть по 10, около 25 минут
  python3 scripts/calibrate.py firms --out out/firms-1401 --seed 1401   # то же на других 20 seed

Надолго ли нанимают (план этапа 3а.1), тоже одной командой:
  python3 scripts/calibrate.py hiring --out out/hiring          # восемь миров по 30 лет, около 15 минут
  python3 scripts/calibrate.py hiring --out out/hiring-1501 --seed 1501   # то же на других 20 seed

Разделение труда (план этапа 3а.2), тоже одной командой:
  python3 scripts/calibrate.py division --out out/division      # шесть миров по 30 лет, около 15 минут
  python3 scripts/calibrate.py division --out out/division-1601 --seed 1601 --main   # четыре мира на других 20 seed
  python3 scripts/calibrate.py division --out out/division --also out/division-1601 --main   # таблицы по 40 мирам

Критерии считает сам `economy --check`. Здесь к ним добавлены абсолютные показатели: критерии сравнивают
цены со 2-м годом и не заметят мир, который рухнул раньше. Пометка в таблице – подсказка, а не критерий.
Нужен Python 3.11 или новее, сторонних пакетов нет.
"""

import argparse
import bisect
import csv
import hashlib
import json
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
    "production.labor_exponent", "production.hungry_productivity", "market.hungry_share",
    "pricing.search.usual_sales",
}  # fmt: skip
# Дополнительные значения там, где важна граница, а не только ×0,5 и ×2.
EXTRA = {"consumption.wardrobe": (25, 35, 70, 85), "initial_goods.tools": (1,), "career.ambition_weight": (0,)}
MIXED = {"goods.food.initial_share": 0.35, "goods.clothes.initial_share": 0.45, "goods.tools.initial_share": 0.2}
OLD_PRICES = {"pricing.rule": "stock"}
# Старые и новые цены на одних seed, с одними фермерами и со смешанным стартом. Последний – мир до новых правил.
COMPARED = {
    "base": ("новые цены, все фермеры", {}),
    "compare.new_mixed": ("новые цены, смешанный старт", MIXED),
    "compare.old_farmers": ("старые цены, все фермеры", OLD_PRICES),
    "compare.old_mixed": ("старые цены, смешанный старт", {**OLD_PRICES, **MIXED}),
    "compare.old_world": (
        "то же без желаемого дохода и тяги амбициозных к выгоде",
        {**OLD_PRICES, **MIXED, "switches.desired_income": False, "career.ambition_weight": 0},
    ),
}
NOVELTIES = ("entertainment", "phones", "standing_out", "envy", "caution", "news")
GROWTH = ("skill", "machines", "reach")
# Правила, которые не дают разорившемуся застрять в нищете.
RESCUE = ("hunger_budget_for_food", "ruined_leave", "living_reserve")
OFF = {name: {f"switches.{name}": False} for name in (*NOVELTIES, *RESCUE, *GROWTH)}
NO_RESCUE = {path: value for name in RESCUE for path, value in OFF[name].items()}
# Опыты этапа 2а. Первые четыре мира отличаются только причинами хотеть телефон.
TREND_WORLDS = {
    "base": ("всё включено", {}),
    "trend.no_envy": ("без зависти", OFF["envy"]),
    "trend.no_standing_out": ("без желания выделиться", OFF["standing_out"]),
    "trend.neither": ("без обоих", {**OFF["envy"], **OFF["standing_out"]}),
    "trend.no_caution": ("без осторожности", OFF["caution"]),
    "trend.no_phones": ("без телефонов", OFF["phones"]),
    "trend.stage1": ("без всех новинок", {path: value for off in OFF.values() for path, value in off.items()}),
    "trend.wardrobe50": ("гардероб 50", {"consumption.wardrobe": 50}),
    "trend.usual85": ("обычные продажи 0,85", {"pricing.search.usual_sales": 0.85}),
    "trend.both": ("гардероб 50 и продажи 0,85", {"consumption.wardrobe": 50, "pricing.search.usual_sales": 0.85}),
}
# Доработка этапа 2а: голод мастеров и новость от знакомых. Первый мир – каким он был до доработки.
REWORK_WORLDS = {
    "rework.before": ("до доработки", {**NO_RESCUE, **OFF["news"]}),
    "rework.no_news": ("правила против нищеты, без новости", OFF["news"]),
    "base": ("всё включено", {}),
    "rework.no_rescue": ("новость, без правил против нищеты", NO_RESCUE),
    "rework.no_food_first": ("без бюджета голодного", OFF["hunger_budget_for_food"]),
    "rework.leave": ("с уходом разорившихся", {"switches.ruined_leave": True}),
    "rework.no_reserve": ("без запаса на долгое дело", OFF["living_reserve"]),
    "rework.no_caution": ("без осторожности", OFF["caution"]),
    "rework.no_envy": ("без зависти", OFF["envy"]),
    "rework.no_news_no_envy": ("без новости и зависти", {**OFF["news"], **OFF["envy"]}),
    "rework.friend_half": ("шанс от знакомого 0,1", {"phones.friend_news": 0.1}),
    "rework.friend_double": ("шанс от знакомого 0,4", {"phones.friend_news": 0.4}),
    "rework.own_half": ("шанс найти самому 0,01", {"phones.own_discovery": 0.01}),
    "rework.own_double": ("шанс найти самому 0,04", {"phones.own_discovery": 0.04}),
}
# Опыты этапа 2б: по одному правилу долой и всё вместе. Последний мир – предложение, а не часть этапа.
GROWTH_WORLDS = {
    "base": ("всё включено", {}),
    "growth.no_skill": ("без опыта", OFF["skill"]),
    "growth.no_machines": ("без машин", OFF["machines"]),
    "growth.no_reach": ("без охвата", OFF["reach"]),
    "growth.none": ("без развития", {path: value for name in GROWTH for path, value in OFF[name].items()}),
    "growth.wardrobe300": ("всё включено, гардероб 300", {"consumption.wardrobe": 300}),
}
# Опыты этапа 2в. Мир «только выбор» отделяет новое правило покупателя от самого качества.
NO_QUALITY = {"switches.quality": False}
NO_CONCERTS = {"switches.concerts": False}
QUALITY_WORLDS = {
    "base": ("всё включено", {}),
    "quality.no_quality": ("без качества", NO_QUALITY),
    "quality.no_concerts": ("без концертов", NO_CONCERTS),
    "quality.neither": ("без обоих", {**NO_QUALITY, **NO_CONCERTS}),
    "quality.stage_2b": ("этап 2б", {**NO_QUALITY, **NO_CONCERTS, "switches.stale_review": False, "switches.need_floor": False}),
    "quality.choice_only": ("новый выбор, но всё простое", {"quality.max": 1, "quality.novice": 1}),
    "quality.fast": ("пробы вдвое короче", {"quality.trial_days": 45, "quality.settle_days": 15}),
    "quality.slow": ("пробы вдвое длиннее", {"quality.trial_days": 180, "quality.settle_days": 60}),
    "quality.no_stale_review": ("без правки голода", {"switches.stale_review": False}),
    "quality.plain": ("без качества, концертов и развития", {**NO_QUALITY, **NO_CONCERTS, **GROWTH_WORLDS["growth.none"][1]}),
}
# Опыты этапа 2в.1. Предположения проверяются на правилах этапа 2в: каждый мир отличается от него одним.
STAGE_2C = {"switches.renewal": False, "switches.need_floor": False, "quality.step": 0.25}
MONEY_WORLDS = {
    "base": ("всё включено", {}),
    "money.stage_2c": ("правила 2в", STAGE_2C),
    "money.budget": ("бюджет вдвое больше", {**STAGE_2C, "market.daily_share": 0.04}),
    "money.wardrobe": ("гардероб 1000", {**STAGE_2C, "consumption.wardrobe": 1000}),
    "money.slow_wardrobe": ("гардероб 1000, носится столько же вещей", {**STAGE_2C, "consumption.wardrobe": 1000, "consumption.clothes_wear": 0.001}),
    "money.renewal": ("гардероб обновляют", {**STAGE_2C, "switches.renewal": True}),
    "money.step": ("шаг пробы 0,5", {**STAGE_2C, "quality.step": 0.5}),
    "money.no_need_floor": ("без дна у цены в нужде", {"switches.need_floor": False}),
    "money.step_double": ("шаг пробы 1", {"quality.step": 1.0}),
    "money.base_budget": ("бюджет вдвое больше, новые правила", {"market.daily_share": 0.04}),
}
LONG_WORLDS = {
    "base": "всё включено",
    "money.stage_2c": "правила 2в",
    "money.renewal": "2в и обновление гардероба",
    "money.no_need_floor": "без дна у цены в нужде",
}
# Опыты этапа 2д.1: каждое правило отдельно и числа дома вдвое больше и меньше.
NO_HOMES = {"switches.housing": False, "switches.furniture": False}
CARE = ("furniture_plenty", "medicine", "lessons", "reserve", "ceiling")
ONE_MARKET = {"switches.distance": False, "switches.land": False, "switches.traders": False}
STAGE_2D2 = {**ONE_MARKET, "furniture.plenty_power": 1.0}
STAGE_2D1 = {**STAGE_2D2, **{f"switches.{name}": False for name in CARE}}
STAGE_2C1 = {**NO_HOMES, **STAGE_2D1, "switches.leftover_floor": False}
HOME_WORLDS = {
    "base": ("всё включено", {}),
    "home.no_furniture": ("без мебели", {"switches.furniture": False}),
    "home.neither": ("без дома и мебели", NO_HOMES),
    "home.stage_2c1": ("этап 2в.1", STAGE_2C1),
    "home.no_leftover_floor": ("без дна распродажи", {"switches.leftover_floor": False}),
    "home.worth_half": ("housing.worth ×0,5", {"housing.worth": 1.44}),
    "home.worth_double": ("housing.worth ×2", {"housing.worth": 5.76}),
    "home.furniture_half": ("furniture.worth ×0,5", {"furniture.worth": 0.08}),
    "home.wear_half": ("износ дома ×0,5", {"housing.yearly_wear": 0.025}),
    "home.wear_double": ("износ дома ×2", {"housing.yearly_wear": 0.1}),
}
LONG_HOME_WORLDS = {
    "base": ("всё включено", {}),
    "home.no_furniture": HOME_WORLDS["home.no_furniture"],
    "home.neither": HOME_WORLDS["home.neither"],
    "home.stage_2c1": HOME_WORLDS["home.stage_2c1"],
    "home.no_renewal": ("этап 2в.1 без обновления гардероба", {**STAGE_2C1, "switches.renewal": False}),
}
# Опыты этапа 2д.2: полный мир без каждого правила (30 лет) и числа вдвое больше и меньше (10 лет).
CARE_WORLDS = {
    "base": ("всё включено", {}),
    "care.no_furniture_plenty": ("без насыщения мебелью", {"switches.furniture_plenty": False}),
    "care.no_medicine": ("без болезней", {"switches.medicine": False}),
    "care.no_lessons": ("без уроков", {"switches.lessons": False}),
    "care.no_reserve": ("без запаса", {"switches.reserve": False}),
    "care.no_ceiling": ("без потолка", {"switches.ceiling": False}),
    "care.stage_2d1": ("этап 2д.1", STAGE_2D1),
}
CARE_NUMBERS = {
    "care.ceiling_6": ("потолок 6", {"ceiling.mean": 6.0}),
    "care.ceiling_10": ("потолок 10", {"ceiling.mean": 10.0}),
    "care.reserve_3": ("запас 3 месяца", {"reserve.months": 3.0}),
    "care.reserve_12": ("запас 12 месяцев", {"reserve.months": 12.0}),
    "care.illness_1": ("1 болезнь в год", {"medicine.illnesses_per_year": 1.0}),
    "care.illness_4": ("4 болезни в год", {"medicine.illnesses_per_year": 4.0}),
}
# Опыты этапа 2г: полный мир без каждого правила (30 лет) и числа вдвое больше и меньше (10 лет).
TRADE_WORLDS = {
    "base": ("всё включено", {}),
    "trade.no_traders": ("без торговцев", {"switches.traders": False}),
    "trade.no_discount": ("без правила цены", {"switches.trader_discount": False}),
    "trade.no_fame": ("без правила заметности", {"switches.trader_fame": False}),
    "trade.first_traders": ("без обоих правил", {"switches.trader_discount": False, "switches.trader_fame": False}),
    "trade.no_land": ("без земли", {"switches.land": False}),
    "trade.no_distance": ("без расстояний", ONE_MARKET),
    "trade.stage_2d2": ("этап 2д.2", STAGE_2D2),
}
TRADE_NUMBERS = {
    "trade.road_001": ("дорога 0,01", {"villages.road_days": 0.01}),
    "trade.road_004": ("дорога 0,04", {"villages.road_days": 0.04}),
    "trade.cart_15": ("повозка 15", {"goods.trade.output": 15.0}),
    "trade.cart_60": ("повозка 60", {"goods.trade.output": 60.0}),
    "trade.land_wide": ("земля 0,5–1,5", {"land.min": 0.5, "land.max": 1.5}),
    "trade.land_wide_alone": ("она же без торговцев", {"land.min": 0.5, "land.max": 1.5, "switches.traders": False}),
}
# Опыты этапа 3а: полный мир без каждого правила (30 лет) и числа вдвое больше и меньше (10 лет).
NO_FIRMS = "firms.no_firms"
FIRM_WORLDS = {
    "base": ("всё включено", {}),
    NO_FIRMS: ("без фирм", {"switches.firms": False}),
    "firms.no_cuts": ("без снижения зарплат", {"switches.wage_cuts": False}),
    "firms.no_caution": ("без осторожности", {"switches.wage_caution": False}),
    "firms.no_place_machines": ("без расчёта машин места", {"switches.place_machines": False}),
    "firms.no_traders": ("без торговцев", {"switches.traders": False}),
}
FIRM_NUMBERS = {
    "firms.manage_0025": ("время на работника 0,025", {"firms.manage_days": 0.025}),
    "firms.manage_01": ("время на работника 0,1", {"firms.manage_days": 0.1}),
    "firms.start_45": ("запас 45 дней", {"firms.start_wages": 45.0}),
    "firms.start_180": ("запас 180 дней", {"firms.start_wages": 180.0}),
    "firms.open_025": ("шанс открыть 0,25", {"firms.open_chance": 0.25}),
    "firms.open_1": ("шанс открыть 1", {"firms.open_chance": 1.0}),
}
# Этап 3а.1: наём по продажам за три месяца и прилавки. Последние три мира – чтобы понять, мешают ли фирмы торговцам.
OLD_HIRING = {"switches.steady_hiring": False, "switches.firm_reach": False}
HIRING_WORLDS = {
    "base": ("оба правила", {"switches.steady_hiring": True}),
    "hiring.old": ("3а", OLD_HIRING),
    "hiring.steady": ("только долгие продажи", {"switches.steady_hiring": True, "switches.firm_reach": False}),
    "hiring.reach": ("только прилавки", {"switches.steady_hiring": False}),
    "hiring.no_firms": ("без фирм", {"switches.firms": False}),
    "hiring.idle": ("оба правила, без торговцев", {"switches.steady_hiring": True, "switches.traders": False}),
    "hiring.old_idle": ("3а, без торговцев", OLD_HIRING | {"switches.traders": False}),
    "hiring.no_firms_idle": ("без фирм и торговцев", {"switches.firms": False, "switches.traders": False}),
}
# В этих мирах ещё нет разделения труда.
for _, changes in HIRING_WORLDS.values():
    changes["switches.division"] = False
# Этап 3а.2. Миры с другим выигрышем – только для справки.
GAINS = {"food": 0.1, "clothes": 0.15, "tools": 0.15, "phones": 0.2, "housing": 0.15, "furniture": 0.15}
DIVISION_WORLDS = {
    "base": ("3а.2", {}),
    "division.old": ("3а.1", {"switches.division": False}),
    "division.steady": ("3а.2 с долгими продажами", {"switches.steady_hiring": True}),
    "division.no_firms": ("без фирм", {"switches.firms": False}),
}
DIVISION_NUMBERS = {
    "division.half": ("выигрыш вдвое меньше", {f"division.{good}": gain / 2 for good, gain in GAINS.items()}),
    "division.double": ("выигрыш вдвое больше", {f"division.{good}": gain * 2 for good, gain in GAINS.items()}),
}
# Минимальных единиц в монете, как `COIN` в ядре.
COIN = 100_000
# Меньше 9 монет – меньше пары дней еды.
POOR = 9 * COIN
# Квантиль Стьюдента 0,975 для 19 степеней свободы.
T95 = 2.093
# То же, когда миров меньше: число степеней свободы от стольких и квантиль, с запасом.
T95_SMALL = ((19, 2.093), (15, 2.131), (12, 2.179), (10, 2.228), (8, 2.306), (6, 2.447), (5, 2.571), (4, 2.776), (3, 3.182), (2, 4.303), (1, 12.706))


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
        # Логические значения, строки, числа и пустые списки в JSON и TOML пишутся одинаково.
        lines.append(f"{key} = {json.dumps(value)}")
    for key, value in table.items():
        if isinstance(value, dict):
            lines.append(to_toml(value, f"{prefix}{key}."))
    return "\n".join(lines)


def variants(config):
    """Имя варианта и отличия от настроек по умолчанию."""
    for name, (_, changes) in COMPARED.items():
        yield name, changes
    for name, (_, changes) in TREND_WORLDS.items():
        if name != "base":
            yield name, changes
    for name, (_, changes) in REWORK_WORLDS.items():
        if name != "base":
            yield name, changes
    for name, (_, changes) in GROWTH_WORLDS.items():
        if name != "base":
            yield name, changes
    for name, (_, changes) in QUALITY_WORLDS.items():
        if name != "base":
            yield name, changes
    for name, (_, changes) in MONEY_WORLDS.items():
        if name != "base":
            yield name, changes
    for name, (_, changes) in HOME_WORLDS.items():
        if name != "base":
            yield name, changes
    for name, (_, changes) in (CARE_WORLDS | CARE_NUMBERS).items():
        if name != "base":
            yield name, changes
    for path, value in leaves(config):
        # Числа старого правила цены при новом ни на что не влияют.
        if path in ("seed", "population") or path.startswith("pricing.stock.") or path.endswith((".inputs", ".initial_share", ".rule")):
            continue
        if isinstance(value, bool):
            yield f"{path}=off", {path: False}
            continue
        yield f"{path}_x0.5", {path: value * 0.5}
        high = 1.0 if path in MAX_ONE else value * 2
        yield f"{path}_{'x2' if high == value * 2 else 'max'}", {path: high}
    for path, values in EXTRA.items():
        for value in values:
            yield f"{path}={value}", {path: value}


def command_run(args, config):
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    stamp_file = out / "stamp.txt"
    stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes() + str(config["seed"]).encode()).hexdigest()
    if stamp_file.exists() and stamp_file.read_text() != stamp:
        sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
    stamp_file.write_text(stamp)
    only = args.only.split(",") if args.only else None
    # Опыты этапа зовут миры полными именами: часть имени совпала бы и с чужими мирами.
    names = HOME_WORLDS if args.command == "home" else None
    todo = [
        (name, changes)
        for name, changes in variants(config)
        if not (out / f"{name}.txt").exists()
        and (name in names if names else not only or any(part in name for part in only))
    ]
    started = time.monotonic()
    for done, (name, changes) in enumerate(todo):
        if args.seconds and time.monotonic() - started > args.seconds:
            print(f"Осталось вариантов: {len(todo) - done}, повторите команду")
            return
        path = out / f"{name}.toml"
        path.write_text(to_toml(changed(config, changes)))
        command = [args.binary, "--check", "--config", path, "--csv", out / f"{name}.csv", "--trends-csv", out / f"{name}-trend.csv"]
        if args.command in ("growth", "quality"):
            command += ["--bots-csv", out / f"{name}-bots.csv"]
        if args.command in ("quality", "money", "home"):
            command += ["--quality-csv", out / f"{name}-quality.csv"]
            if args.command in ("money", "home"):
                command += ["--wealth-csv", out / f"{name}-wealth.csv"]
            if name != "base":
                # Критерии нужны только основному миру, без них прогон втрое короче.
                command[1:2] = ["--seeds", str(SEEDS)]
        result = subprocess.run(command, capture_output=True, text=True)
        text = result.stdout + result.stderr
        (out / f"{name}.txt").write_text(text)
        print(f"{name}: " + ("готово" if "--check" not in command else f"не выполнены {failed(text) or 'нет'}"), flush=True)


def failed(text):
    if "Выполнено" not in text:
        return "запуск: " + (text.strip().splitlines() or ["пусто"])[-1]
    return ", ".join(re.findall(r"^НЕТ\s+(\d+)\.", text, re.M))


def number(text):
    """Пустая ячейка – показателя нет, слово (название профессии) остаётся словом."""
    try:
        return float(text)
    except ValueError:
        return text or None


def read(path):
    with open(path) as file:
        return [{key: number(value) for key, value in row.items()} for row in csv.DictReader(file)]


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
    final = year(last // YEAR)
    result = {"peak": [], "end": []}
    for good in GOODS:
        column = f"{good}_price"
        initial = config["goods"][good]["initial_price"]
        months = {r["day"] for r in year(1) if r["day"] > 0}
        peak = max(mean([r[column] for r in rows if r["day"] == day]) for day in months)
        result["peak"].append(peak / initial)
        result["end"].append(mean([r[column] for r in final]) / initial)
    spending = [r["clothes_price"] * r["clothes_sales"] / 30 / supply for r in final]
    result["clothes_spending"] = mean(spending)
    result["gini"] = mean([r["money_gini"] for r in final])
    result["hungry"] = mean([r["hungry_share"] for r in rows if r["day"] > WARMUP])
    result["output"] = [mean([r[f"{good}_output"] for r in final]) for good in GOODS]
    return result


def command_table(args, config):
    print("Цены – еда / одежда / инструменты. Пик и 10-й год – к стартовой цене, критерии 2, 3 и 7 – худшее по seed.\n")
    print(
        "| Вариант | Не выполнены | Продажи, мин. | Цена к 2-му году | Последний год ко 2-му | Голодных "
        "| Пик 1-го года | 10-й год | На одежду, % денег в день | Джини | Выпуск в месяц | Пометка |"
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
            f"| {measured(text, 7)} | {item['hungry']:.2%} "
            f"| {slashed(item['peak'], '.1f')} | {slashed(item['end'], '.2f')} | {item['clothes_spending']:.2%} | {item['gini']:.2f} "
            f"| {output} | {'цены рухнули' if min(item['end']) < 0.05 else ''} |"
        )


def interval(values):
    """Среднее, половина 95% интервала и число seed с положительной разницей."""
    if len(values) != SEEDS:
        sys.exit(f"нужны {SEEDS} seed, есть {len(values)}")
    error = statistics.stdev(values) / math.sqrt(len(values))
    return mean(values), T95 * error, sum(value > 0 for value in values)


def by_seed(rows):
    result = {}
    for row in rows:
        result.setdefault(row["seed"], []).append(row)
    return result


def autocorrelation(values, lag):
    center = mean(values)
    shifts = [value - center for value in values]
    return sum(a * b for a, b in zip(shifts, shifts[lag:])) / sum(a * a for a in shifts)


def price_behaviour(runs, good):
    """После 2-го года: изменение за месяц, размах внутри года, волны и разброс между продавцами."""
    result = {"change": [], "range": [], "lag3": [], "lag6": [], "spread": []}
    for rows in runs.values():
        rows = [r for r in rows if r["day"] > 2 * YEAR]
        prices = [r[f"{good}_price"] for r in rows]
        changes = [new / old - 1 for old, new in zip(prices, prices[1:])]
        years = [prices[i : i + 12] for i in range(0, len(prices), 12)]
        result["change"].append(mean([abs(change) for change in changes]))
        result["range"].append(mean([(max(year) - min(year)) / mean(year) for year in years]))
        result["lag3"].append(autocorrelation(changes, 3))
        result["lag6"].append(autocorrelation(changes, 6))
        spread = [(r[f"{good}_asked_high"] - r[f"{good}_asked_low"]) / r[f"{good}_asked_median"] for r in rows]
        result["spread"].append(mean(spread))
    return {key: mean(values) for key, values in result.items()}


def command_compare(args, config):
    table = []
    for name, (title, changes) in COMPARED.items():
        text = (args.out / f"{name}.txt").read_text()
        rows = read(args.out / f"{name}.csv")
        item = summary(changed(config, changes), rows)
        prices = [price_behaviour(by_seed(rows), good) for good in GOODS]
        goods = lambda key, form: " / ".join(format(price[key], form) for price in prices)
        final = [r for r in rows if r["day"] > max(r["day"] for r in rows) - YEAR]
        groups = [(r[f"resolve{g}_bots"], r[f"resolve{g}_satisfaction"]) for r in final for g in GROUPS]
        table.append(
            {
                "": title,
                "Не выполнены": failed(text) or "–",
                "2. Продажи, мин.": measured(text, 2),
                "3. Цена к 2-му году": measured(text, 3),
                "4. Дней без работников": measured(text, 4),
                "5. Голодных, худший seed": measured(text, 5),
                "6. Скорость": measured(text, 6),
                "7. Последний год ко 2-му": measured(text, 7),
                "Пик 1-го года к старту": " / ".join(f"{value:.2f}" for value in item["peak"]),
                "Цена 10-го года к старту": " / ".join(f"{value:.2f}" for value in item["end"]),
                "Изменение цены за месяц": goods("change", ".2%"),
                "Размах цены за год": goods("range", ".1%"),
                "Связь с изменением 3 мес. назад": goods("lag3", "+.2f"),
                "Связь с изменением 6 мес. назад": goods("lag6", "+.2f"),
                "Разброс между продавцами": goods("spread", ".0%"),
                "Голодных в среднем": f"{item['hungry']:.2%}",
                "Работников на 10-м году": " / ".join(f"{mean([r[f'{g}_workers'] for r in final]):.0f}" for g in GOODS),
                "Выпуск в месяц": " / ".join(f"{value:.0f}" for value in item["output"]),
                "Удовлетворённость": f"{sum(n * s for n, s in groups) / sum(n for n, _ in groups):.3f}",
                "Джини": f"{item['gini']:.3f}",
            }
        )
    print("Через черту – еда / одежда / инструменты. Критерии 2–5 и 7 – худшее по seed, колебания – после 2-го года.\n")
    for number, key in enumerate(table[0]):
        print(f"| {key} | " + " | ".join(column[key] for column in table) + " |")
        if number == 0:
            print("|" + "---|" * (len(table) + 1))


# Сравнения внутри одного seed: общий для групп шум мира вычитается.
# «Середина лучше всех», только если группа 3 обгоняет и 1, и 5: обгон одной первой – это насыщение.
CONTRASTS = {"5 − 1": (4, 0), "3 − 1": (2, 0), "5 − 3": (4, 2)}


def show_interval(values, digits):
    center, half, positive = interval(values)
    return (
        f"{center:+.{digits}f} (от {center - half:+.{digits}f} до {center + half:+.{digits}f}), "
        f"больше нуля {positive} из {len(values)}"
    )


def command_traits(args, _config):
    runs = by_seed([r for r in read(args.out / f"{args.variant}.csv") if r["day"] > WARMUP])
    metrics = {
        "Деньги": ("money", 1, 0),
        "Доход в день": ("income", 1, 1),
        "Удовлетворённость": ("satisfaction", 1, 4),
        "Переходов на бота в год": ("career_changes", 12, 3),
    }
    for trait, name in (("resolve", "Решимость"), ("ambition", "Амбициозность")):
        first = [rows[0] for rows in runs.values()]
        sizes = " / ".join(f"{mean([row[f'{trait}{g}_bots'] for row in first]):.0f}" for g in GROUPS)
        print(f"\n### {name}, ботов в группах {sizes}\n")
        print("| | 1 | 2 | 3 | 4 | 5 | " + " | ".join(CONTRASTS) + " |\n" + "|---" * 9 + "|")
        for title, (column, scale, digits) in metrics.items():
            table = []
            for rows in runs.values():
                bots = lambda g: rows[0][f"{trait}{g}_bots"] if column == "career_changes" else 1
                table.append([mean([r[f"{trait}{g}_{column}"] for r in rows]) * scale / bots(g) for g in GROUPS])
            cells = [f"{mean(values):.{digits}f}" for values in zip(*table)]
            cells += [show_interval([row[a] - row[b] for row in table], digits) for a, b in CONTRASTS.values()]
            print(f"| {title} | " + " | ".join(cells) + " |")


# Сила правила «амбициозного манит выгода».
DRIVES = {
    "без правила": "career.ambition_weight=0",
    "×0,5": "career.ambition_weight_x0.5",
    "по умолчанию": "base",
    "×2": "career.ambition_weight_x2",
}
MIXES = {
    "высокие обе": lambda bot: bot["resolve"] >= 0.6 and bot["ambition"] >= 0.6,
    "только решимость": lambda bot: bot["resolve"] >= 0.6 and bot["ambition"] < 0.4,
    "только амбициозность": lambda bot: bot["resolve"] < 0.4 and bot["ambition"] >= 0.6,
    "низкие обе": lambda bot: bot["resolve"] < 0.4 and bot["ambition"] < 0.4,
}


def command_ambition(args, _config):
    worlds, movers = {}, {}
    for title, name in DRIVES.items():
        path = args.out / f"{name}-bots.csv"
        command = [args.binary, "--config", args.out / f"{name}.toml", "--years", "1", "--seeds", str(SEEDS)]
        subprocess.run([*command, "--bots-csv", path], check=True, capture_output=True)
        movers[title] = by_seed(read(path))
        worlds[title] = by_seed(read(args.out / f"{name}.csv"))
    header = lambda first: print(f"\n| {first} | " + " | ".join(DRIVES) + " |\n" + "|---" * (len(DRIVES) + 1) + "|")

    groups = {
        f"{name} {g / 5:.1f}–{(g + 1) / 5:.1f}": lambda bot, trait=trait, g=g: min(int(bot[trait] * 5), 4) == g
        for trait, name in (("ambition", "амбициозность"), ("resolve", "решимость"))
        for g in range(5)
    } | MIXES
    print("Ушли из фермеров к 60-му / 360-му дню")
    header("Группа")
    for name, belongs in groups.items():
        cells = []
        for runs in movers.values():
            own = [bot["first_move"] or math.inf for bots in runs.values() for bot in bots if belongs(bot)]
            cells.append(" / ".join(f"{mean([day <= limit for day in own]):.1%}" for limit in (60, 360)))
        print(f"| {name} | " + " | ".join(cells) + " |")

    print("\nПервые 100 ушедших (в скобках – доля группы среди всех ботов)")
    header("")
    first = {
        title: [sorted((b for b in bots if b["first_move"]), key=lambda b: b["first_move"])[:100] for bots in runs.values()]
        for title, runs in movers.items()
    }
    for trait, name in (("resolve", "средняя решимость"), ("ambition", "средняя амбициозность")):
        print(f"| {name} | " + " | ".join(f"{mean([b[trait] for w in ws for b in w]):.3f}" for ws in first.values()) + " |")
    everyone = [bot for bots in movers["без правила"].values() for bot in bots]
    for name, belongs in MIXES.items():
        share = mean([belongs(bot) for bot in everyone])
        cells = [f"{mean([belongs(b) for w in ws for b in w]):.1%}" for ws in first.values()]
        print(f"| {name} ({share:.1%}) | " + " | ".join(cells) + " |")

    print("\nОкупается ли амбициозность: разница групп за 2–10-й годы")
    header("")
    for column, name, digits in (("money", "деньги", 0), ("income", "доход в день", 1)):
        for contrast, (a, b) in CONTRASTS.items():
            cells = []
            for runs in worlds.values():
                rows = [[r for r in own if r["day"] > WARMUP] for own in runs.values()]
                gap = lambda r: r[f"ambition{a + 1}_{column}"] - r[f"ambition{b + 1}_{column}"]
                cells.append(show_interval([mean([gap(r) for r in own]) for own in rows], digits))
            print(f"| {name}, {contrast} | " + " | ".join(cells) + " |")

    print("\nМир целиком. Критерии – худшее по seed, остальное – средние за 2–10-й годы, в скобках разница с миром без правила")
    header("")
    texts = [(args.out / f"{name}.txt").read_text() for name in DRIVES.values()]
    print("| не выполнены | " + " | ".join(failed(text) or "–" for text in texts) + " |")
    for number in range(1, 8):
        print(f"| критерий {number} | " + " | ".join(measured(text, number) for text in texts) + " |")
    changes = lambda r: 12 * sum(r[f"ambition{g}_career_changes"] for g in GROUPS) / 1000
    totals = {
        "выпуск еды": (lambda r: r["food_output"], 0),
        "выпуск одежды": (lambda r: r["clothes_output"], 0),
        "выпуск инструментов": (lambda r: r["tools_output"], 1),
        "Джини": (lambda r: r["money_gini"], 4),
        "голодных, %": (lambda r: 100 * r["hungry_share"], 3),
        "переходов на бота в год": (changes, 4),
    }
    for name, (value, digits) in totals.items():
        yearly = [[mean([value(r) for r in own if r["day"] > WARMUP]) for own in runs.values()] for runs in worlds.values()]
        cells = [f"{mean(yearly[0]):.{digits}f}"]
        for values in yearly[1:]:
            gap = show_interval([new - old for new, old in zip(values, yearly[0])], digits)
            cells.append(f"{mean(values):.{digits}f} ({gap})")
        print(f"| {name} | " + " | ".join(cells) + " |")


def command_movers(args, _config):
    path = args.out / "movers.csv"
    command = [args.binary, "--config", args.config, "--years", "2", "--seeds", str(SEEDS), "--bots-csv", path]
    subprocess.run(command, check=True, capture_output=True)
    runs = {seed: {} for seed in range(1, SEEDS + 1)}
    for row in read(path):
        bot = runs[row["seed"]].setdefault(row["bot"], {**row, "incomes": []})
        bot["incomes"].append(row["income"])
        bot.update(first_move=row["first_move"], money=row["money"])

    print("Доля ушедших из фермеров к концу месяца, %\n")
    months = (2, 3, 4, 6, 12, 24)
    print("| Решимость | " + " | ".join(f"{month}-й" for month in months) + " |\n" + "|---" * (len(months) + 1) + "|")
    everyone = [bot for bots in runs.values() for bot in bots.values()]
    for group in GROUPS:
        own = [bot for bot in everyone if min(int(bot["resolve"] * 5), 4) == group - 1]
        gone = [mean([(b["first_move"] or math.inf) <= 30 * month for b in own]) for month in months]
        print(f"| {group} | " + " | ".join(f"{share:.0%}" for share in gone) + " |")

    # Первые – сто ушедших раньше всех в своём мире, вторая волна – остальные ушедшие.
    metrics = {
        "Решимость": (lambda bot: bot["resolve"], 2),
        "Доход в 1-й год": (lambda bot: bot["incomes"][0], 0),
        "Доход во 2-й год": (lambda bot: bot["incomes"][1], 0),
        "Доход за два года": (lambda bot: mean(bot["incomes"]), 0),
        "Деньги в конце 2-го года": (lambda bot: bot["money"], 0),
    }
    print("\n| | Первые 100 | Ушли позже | Не уходили | Первые − позже | Первые − не уходили |\n" + "|---" * 6 + "|")
    groups = []
    for bots in runs.values():
        moved = sorted((b for b in bots.values() if b["first_move"]), key=lambda b: (b["first_move"], b["bot"]))
        groups.append((moved[:100], moved[100:], [b for b in bots.values() if not b["first_move"]]))
    for title, (value, digits) in metrics.items():
        table = [[mean([value(bot) for bot in group]) for group in world] for world in groups]
        cells = [f"{mean(column):.{digits}f}" for column in zip(*table)]
        cells += [show_interval([row[0] - row[other] for row in table], digits) for other in (1, 2)]
        print(f"| {title} | " + " | ".join(cells) + " |")
    print("\nУшли сотыми: день", mean([world[0][-1]["first_move"] for world in groups]))


def show_gap(new, old, digits, scale=1):
    """Парная разница миров на одних seed: среднее, 95% интервал и разброс между seed."""
    gaps = [(a - b) * scale for a, b in zip(new, old, strict=True)]
    center, half, _ = interval(gaps)
    mark = "**" if abs(center) > half else ""
    return (
        f"{mark}{center:+.{digits}f}{mark} (от {center - half:+.{digits}f} до {center + half:+.{digits}f}; "
        f"разброс {statistics.stdev(gaps):.{digits}f})"
    )


def table(header, rows):
    print("\n| " + " | ".join(header) + " |\n" + "|---" * len(header) + "|")
    for row in rows:
        print("| " + " | ".join(row) + " |")


def command_trends(args, config):
    args.only = "base,trend."
    args.seconds = None
    command_run(args, config)
    monthly = {name: by_seed(read(args.out / f"{name}.csv")) for name in TREND_WORLDS}
    trends = {name: read(args.out / f"{name}-trend.csv") for name in TREND_WORLDS}
    texts = {name: (args.out / f"{name}.txt").read_text() for name in TREND_WORLDS}
    title = lambda name: TREND_WORLDS[name][0]
    appeared = config["phones"]["available_from"] - 1

    def average(name, value, start=appeared, end=math.inf):
        """Среднее по месяцам промежутка, отдельно для каждого seed."""
        return [mean([value(r) for r in rows if start < r["day"] <= end]) for rows in monthly[name].values()]

    def compared(names, metrics, start=appeared, end=math.inf):
        for text, (value, digits, scale) in metrics.items():
            first = average(names[0], value, start, end)
            row = [text, f"{mean(first) * scale:.{digits}f}"]
            for name in names[1:]:
                values = average(name, value, start, end)
                row.append(f"{mean(values) * scale:.{digits}f}: {show_gap(values, first, digits, scale)}")
            yield row

    column = lambda name: lambda r: r[name]
    everyone = lambda key: lambda r: sum(r[f"envy{g}_{key}"] * r[f"envy{g}_bots"] for g in GROUPS) / sum(
        r[f"envy{g}_bots"] for g in GROUPS
    )
    print("Парные разницы на одних и тех же seed, в скобках 95% интервал и разброс (обычное отклонение) между seed.")
    print("Жирным – интервал не включает ноль. Интервалы не поправлены на число сравнений.")

    print("\n## Критерии")
    table(["Мир", *map(str, range(1, 11))], [[title(n), *(measured(texts[n], i) for i in range(1, 11))] for n in TREND_WORLDS])

    four = list(TREND_WORLDS)[:5]
    print("\n## Причины хотеть телефон\n\nВ каждом столбце – мир и его разница с миром «всё включено».")
    metrics = {
        "Владельцев через 2 года, %": ("owners", 1, 100),
        "То же, самые завистливые 20%": ("envious_owners", 1, 100),
        "То же, самые независтливые 20%": ("calm_owners", 1, 100),
        "Первые покупатели: амбициозность минус средняя": ("leaders_ambition", 3, 1),
        "Первые покупатели: решимость минус средняя": ("leaders_resolve", 3, 1),
        "Первые покупатели: завистливость минус средняя": ("leaders_envy", 3, 1),
        "Соседство: знакомые рядом": ("near", 3, 1),
        "Соседство: знакомые далеко": ("far", 3, 1),
        "Купили телефон за 10 лет, ботов": ("buyers", 0, 1),
    }
    rows = []
    for text, (key, digits, scale) in metrics.items():
        values = {name: [r[key] for r in trends[name]] for name in four}
        center, half, _ = interval([v * scale for v in values["base"]])
        row = [text, f"{center:.{digits}f} (от {center - half:.{digits}f} до {center + half:.{digits}f})"]
        for name in four[1:]:
            row.append(f"{mean(values[name]) * scale:.{digits}f}: {show_gap(values[name], values['base'], digits, scale)}")
        rows.append(row)
    table(["", *map(title, four)], rows)

    world = {
        "Телефонов продано в месяц": (column("phones_sales"), 1, 1),
        "Цена телефона, монет": (column("phones_price"), 0, 1 / COIN),
        "Работают мастерами": (column("phones_workers"), 1, 1),
        "Голодных, %": (column("hungry_share"), 2, 100),
        "Джини": (column("money_gini"), 3, 1),
        "Едой и одеждой, %": (everyone("satisfaction"), 1, 100),
        "Удовольствиями, %": (everyone("pleasure"), 1, 100),
        "Связью, %": (everyone("connection"), 1, 100),
        "Еды за месяц": (column("food_output"), 0, 1),
        "Одежды за месяц": (column("clothes_output"), 0, 1),
        "Инструментов за месяц": (column("tools_output"), 0, 1),
    }
    print("\n## Мир целиком, 3–10-й годы")
    table(["", *map(title, four)], compared(four, world, appeared + 30))

    print("\n## Кто выигрывает от зависти, 3–10-й годы\n\nМир с завистью минус такой же мир без неё, по группам завистливости.")
    groups = {
        "Деньги, монет": ("money", 0, 1 / COIN),
        "Доход в день, монет": ("income", 2, 1 / COIN),
        "Голодных, %": ("hungry_share", 2, 100),
        "Едой и одеждой, %": ("satisfaction", 2, 100),
        "Удовольствиями, %": ("pleasure", 2, 100),
        "Связью, %": ("connection", 2, 100),
    }
    rows = []
    for text, (key, digits, scale) in groups.items():
        gain = {g: [average(name, column(f"envy{g}_{key}")) for name in ("base", "trend.no_envy")] for g in GROUPS}
        cells = [show_gap(*gain[g], digits, scale) for g in GROUPS]
        difference = [[a - b for a, b in zip(*gain[g])] for g in (5, 1)]
        rows.append([text, *cells, show_gap(*difference, digits, scale)])
    table(["", *(f"группа {g}" for g in GROUPS), "5 − 1"], rows)

    print("\n## Артисты: мир с телефонами минус мир без них")
    shows = {
        "Билетов в месяц": (column("shows_sales"), 0, 1),
        "Цена билета, монет": (column("shows_price"), 3, 1 / COIN),
        "Выручка артистов в месяц, монет": (lambda r: r["shows_sales"] * r["shows_price"], 0, 1 / COIN),
        "Артистов": (column("shows_workers"), 1, 1),
    }
    for text, start, end in (("первая волна, 3–4-й годы", appeared, appeared + 2 * YEAR), ("5–10-й годы", appeared + 2 * YEAR, math.inf)):
        table([text, title("trend.no_phones"), title("base")], compared(["trend.no_phones", "base"], shows, start, end))

    print("\n## Волны: телефонов продано за полгода")
    halves = range(appeared, 10 * YEAR, YEAR // 2)
    sold = {start: [6 * v for v in average("base", column("phones_sales"), start, start + YEAR // 2)] for start in halves}
    rows = []
    for start, values in sold.items():
        center, half, _ = interval(values)
        row = [f"{start // YEAR + 1}-й год, {start % YEAR // (YEAR // 2) + 1}-е", f"{center:.0f} (от {center - half:.0f} до {center + half:.0f})", f"{statistics.stdev(values):.0f}"]
        rows.append([*row, show_gap(values, sold[start - YEAR // 2], 0) if start > appeared else "–"])
    table(["Полугодие", "Продано", "Разброс", "К прошлому полугодию"], rows)

    print("\n## Толк от амбициозности, 3–10-й годы\n\nРазница групп внутри мира, затем – насколько она изменилась от новинок.")
    rows = []
    for text, (key, digits, scale) in {**groups, "Статусом, %": ("status", 2, 100)}.items():
        for a, b in ((5, 1), (4, 2)):
            gap = lambda r: r[f"ambition{a}_{key}"] - r[f"ambition{b}_{key}"]
            new, old = average("base", gap), average("trend.stage1", gap)
            zero = [0] * SEEDS
            cells = [show_gap(old, zero, digits, scale), show_gap(new, zero, digits, scale), show_gap(new, old, digits, scale)]
            rows.append([f"{text}, {a} − {b}", *cells])
    table(["", title("trend.stage1"), title("base"), "изменение"], rows)

    print("\n## Гардероб и обычные продажи, 3–10-й годы")
    names = ["base", "trend.wardrobe50", "trend.usual85", "trend.both"]
    prices = {f"Цена: {g}": (column(f"{g}_price"), 2, 1 / COIN) for g in GOODS}
    table(["", *map(title, names)], compared(names, {**world, **prices}, appeared + 30))
    print("\nНе выполнены: " + "; ".join(f"{title(name)} – {failed(texts[name]) or 'нет'}" for name in names))
    # Главный вывод калибровки этапа 1 про usual_sales: чем он выше, тем больше выпуск и ровнее деньги.
    rows = []
    for text, (value, digits, scale) in {**world, **prices}.items():
        effect = lambda new, old: [a - b for a, b in zip(average(new, value, appeared + 30), average(old, value, appeared + 30))]
        wide, narrow = effect("trend.usual85", "base"), effect("trend.both", "trend.wardrobe50")
        zero = [0] * SEEDS
        rows.append([text, show_gap(wide, zero, digits, scale), show_gap(narrow, zero, digits, scale), show_gap(narrow, wide, digits, scale)])
    table(["Что меняет переход с 0,75 на 0,85", "гардероб 100", "гардероб 50", "разница эффектов"], rows)


def command_rework(args, config):
    """Голод мастеров и новость от знакомых: что изменила доработка этапа 2а."""
    args.only = "base,rework."
    args.seconds = None
    command_run(args, config)
    names = list(REWORK_WORLDS)
    title = lambda name: REWORK_WORLDS[name][0]
    texts = {name: (args.out / f"{name}.txt").read_text() for name in names}
    trends = {name: read(args.out / f"{name}-trend.csv") for name in names}
    monthly = {name: by_seed(read(args.out / f"{name}.csv")) for name in names}
    appeared = config["phones"]["available_from"] - 1
    show = lambda values, digits=3: "{0:.{d}f} (от {1:.{d}f} до {2:.{d}f})".format(
        (i := interval(values))[0], i[0] - i[1], i[0] + i[1], d=digits
    )
    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.")

    print("\n## Критерии")
    table(["Мир", *map(str, range(1, 11))], [[title(n), *(measured(texts[n], i) for i in range(1, 11))] for n in names])

    print("\n## Голод, 3–10-й годы, и дополнительные меры моды\n\nСоседство и пятна: 1 – знакомство ни при чём.")
    rows = []
    for name in names:
        hunger, before = (
            [100 * mean([r["hungry_share"] for r in rows if r["day"] > appeared]) for rows in monthly[world].values()]
            for world in (name, names[0])
        )
        column = lambda key: [row[key] for row in trends[name]]
        rows.append([
            title(name), show(hunger, 2), show_gap(hunger, before, 2), show(column("near")), show(column("near_180")),
            show(column("circle_6"), 2), show(column("circle_12"), 2),
        ])  # fmt: skip
    table(["Мир", "Голодных, %", "к миру до доработки", "Соседство 30 дней", "Соседство 180 дней", "Пятна, 6 мес.", "Пятна, 12 мес."], rows)

    print("\n## Как идёт волна: знают и владеют, ботов")
    days = [appeared + 90 * i for i in range(1, 13)]
    rows = []
    for name in names:
        for text, key in (("знают", "phone_known"), ("владеют", "phone_owners")):
            count = lambda day: mean([r[key] for rows in monthly[name].values() for r in rows if r["day"] == day])
            rows.append([f"{title(name)}: {text}", *(f"{count(day):.0f}" for day in days)])
    table(["Месяц волны", *(str(3 * i) for i in range(1, 13))], rows)

    print(f"\n## Нищие: денег меньше {POOR // COIN} монет, ботов на мир в конце года")
    worlds = ("rework.before", "rework.no_news", "base", "rework.leave")
    poor = {}
    for name in worlds:
        path = args.out / f"{name}-bots.csv"
        if not path.exists():
            command = [args.binary, "--config", args.out / f"{name}.toml", "--seeds", str(SEEDS), "--bots-csv", path]
            subprocess.run(command, check=True, capture_output=True)
        with path.open() as file:
            for row in csv.DictReader(file):
                counts = poor.setdefault((name, int(row["year"])), {}).setdefault(row["seed"], [0, 0])
                is_poor = float(row["money"]) < POOR
                counts[0] += is_poor
                counts[1] += is_poor and row["profession"] == "phones"
    rows = []
    for year in range(2, 11):
        row = [str(year)]
        for name in worlds:
            everyone, masters = zip(*poor[name, year].values())
            row.append(f"{mean(everyone):.1f}, мастеров {mean(masters):.1f}")
        first, last = ([c[0] for c in poor[name, year].values()] for name in ("rework.before", "base"))
        rows.append([*row, show_gap(last, first, 1)])
    table(["Год", *map(title, worlds), "всё включено минус до"], rows)


def command_growth(args, config):
    """Развитие мастеров: кто делает товар, кто богатеет, кто остаётся без дохода и что даёт каждое правило."""
    args.only = "base,growth."
    args.seconds = None
    command_run(args, config)
    names = list(GROWTH_WORLDS)
    title = lambda name: GROWTH_WORLDS[name][0]
    texts = {name: (args.out / f"{name}.txt").read_text() for name in names}
    monthly = {name: by_seed(read(args.out / f"{name}.csv")) for name in names}
    goods = (*GOODS, "shows", "phones")
    made = (*GOODS, "phones")
    years = range(1, 11)
    in_year = lambda rows, year: [r for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR]
    column = lambda key: lambda r: r[key]
    zero = [0] * SEEDS

    def yearly(name, value, year):
        """Среднее по месяцам года, отдельно для каждого seed. Пустых месяцев у телефонов до 3-го года не считаем."""
        result = []
        for rows in monthly[name].values():
            values = [value(r) for r in in_year(rows, year)]
            result.append(mean([v for v in values if v is not None] or [0]))
        return result

    def show(values, digits=2, scale=1):
        center, half, _ = interval([v * scale for v in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})"

    # Цены базового года – из мира без развития, одни для всех миров.
    base_year = {good: 5 if good == "phones" else 2 for good in goods}
    prices = {good: yearly("growth.none", column(f"{good}_price"), base_year[good]) for good in goods}

    def volume(name, kind, year, which=goods):
        """Выпуск или продажи за год в ценах базового года."""
        parts = [[12 * v * p for v, p in zip(yearly(name, column(f"{g}_{kind}"), year), prices[g])] for g in which]
        return [sum(values) for values in zip(*parts)]

    usual = volume("growth.none", "output", 10, made)
    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.")
    print("Интервалы не поправлены на число сравнений.")

    print("\n## Критерии")
    numbers = range(1, 14)
    table(["Мир", "Не выполнены", *map(str, numbers)], [[title(n), failed(texts[n]) or "–", *(measured(texts[n], i) for i in numbers)] for n in names])

    print("\n## Сколько мастеров делает 80% товара, в среднем за год\n\nВсё включено / без развития.")
    rows = []
    for year in years:
        cell = lambda name, good: f"{mean(yearly(name, column(f'{good}_main_makers'), year)):.0f}"
        rows.append([str(year), *(f"{cell('base', g)} / {cell('growth.none', g)}" for g in goods)])
    table(["Год", *goods], rows)
    rows = []
    for good in goods:
        makers = {name: yearly(name, column(f"{good}_main_makers"), 10) for name in names}
        rows.append([good, show(makers["base"], 0), *(show_gap(makers["base"], makers[n], 0) for n in names[1:5])])
    print("\n10-й год: всё включено минус каждый другой мир.")
    table(["Товар", title("base"), *(f"минус «{title(n)}»" for n in names[1:5])], rows)

    print("\n## Развитие по годам, всё включено")
    rows = []
    for year in years:
        cells = [f"{mean(yearly('base', column(f'{g}_{key}'), year)):.{d}f}" for key, d in (("skill", 2), ("machines", 0), ("reach", 0)) for g in goods]
        halls = [f"{mean(yearly('base', column(key), year)):.0f}" for key in ("largest_hall", "largest_audience")]
        rows.append([str(year), *(" / ".join(cells[i : i + 5]) for i in (0, 5, 10)), *halls])
    print("\nЧерез черту – " + " / ".join(goods) + ".")
    table(["Год", "Средний опыт", "Машин всего", "Средний охват", "Самый большой зал", "Зрителей в день"], rows)

    print("\n## Деньги, голод и торговля по годам\n\nВсё включено / без развития.")
    changes = lambda r: 12 * sum(r[f"ambition{g}_career_changes"] for g in GROUPS) / config["population"]
    # Какая часть всех денег за день переходит из рук в руки.
    turnover = lambda r: sum((r[f"{g}_price"] or 0) * r[f"{g}_sales"] for g in goods) / 30 / r["money_supply"]
    metrics = {
        "Джини": (column("money_gini"), 2, 1),
        "Денег у богатых 10%, %": (column("top10_money_share"), 0, 100),
        "Голодных, %": (column("hungry_share"), 1, 100),
        "Денег тратят за день, %": (turnover, 2, 100),
        "Смен профессии на бота в год": (changes, 2, 1),
    }
    rows = []
    for year in years:
        cells = [[f"{mean(yearly(n, value, year)) * scale:.{d}f}" for n in ("base", "growth.none")] for value, d, scale in metrics.values()]
        sold = [f"{mean(volume(n, 'sales', year)) / mean(volume('growth.none', 'sales', 2)):.2f}" for n in ("base", "growth.none")]
        rows.append([str(year), *(" / ".join(pair) for pair in [*cells, sold])])
    table(["Год", *metrics, "Продажи к 2-му году без развития"], rows)
    rows = []
    for year in years:
        cells = []
        for good in goods:
            pair = [mean([v / p for v, p in zip(yearly(n, column(f"{good}_price"), year), prices[good])]) for n in ("base", "growth.none")]
            cells.append(" / ".join(f"{value:.2f}" for value in pair) if pair[0] else "–")
        rows.append([str(year), *cells])
    print("\nЦены к базовому году мира без развития.")
    table(["Год", *goods], rows)

    # Данные ботов: год -> бот -> строка.
    print("\n## Вклад каждого правила, 10-й год")
    bots = {}
    for name in names:
        worlds = bots[name] = {}
        for row in read(args.out / f"{name}-bots.csv"):
            worlds.setdefault(row["seed"], {}).setdefault(int(row["year"]), {})[int(row["bot"])] = row
    food_price = {name: {year: dict(zip(monthly[name], yearly(name, column("food_price"), year))) for year in years} for name in names}
    # Почти без дохода: за день в среднем меньше цены дневной еды.
    is_poor = lambda name, seed, row: row["income"] < food_price[name][int(row["year"])][seed]
    poor_share = lambda name, year: [
        mean([is_poor(name, seed, row) for row in world[year].values()]) for seed, world in bots[name].items()
    ]
    rows = []
    summaries = {
        "Выпуск к миру без развития": (lambda n: [a / b for a, b in zip(volume(n, "output", 10, made), usual)], 2, 1),
        "Продажи к миру без развития": (lambda n: [a / b for a, b in zip(volume(n, "sales", 10), volume("growth.none", "sales", 10))], 2, 1),
        "Почти без дохода, %": (lambda n: poor_share(n, 10), 1, 100),
        "Цена еды к базовому году": (lambda n: [a / b for a, b in zip(yearly(n, column("food_price"), 10), prices["food"])], 2, 1),
        "Цена одежды": (lambda n: [a / b for a, b in zip(yearly(n, column("clothes_price"), 10), prices["clothes"])], 2, 1),
        "Самый большой зал": (lambda n: yearly(n, column("largest_hall"), 10), 0, 1),
    } | {text: (lambda n, value=value: yearly(n, value, 10), d, scale) for text, (value, d, scale) in metrics.items()}
    for text, (value, digits, scale) in summaries.items():
        values = {name: value(name) for name in names}
        row = [text, show(values["base"], digits, scale)]
        row += [f"{mean(values[n]) * scale:.{digits}f}: {show_gap(values[n], values['base'], digits, scale)}" for n in names[1:]]
        rows.append(row)
    print("\nВ столбцах – значение и разница с миром «всё включено».")
    table(["", *map(title, names)], rows)

    print("\n## Кто становится крупнейшим, конец 10-го года\n\nДесять крупнейших по выпуску за год минус остальные в той же профессии.")
    traits = {
        "Амбициозность": (column("ambition"), 3),
        "Решимость": (column("resolve"), 3),
        "Талант": (column("talent"), 3),
        "Деньги на старте, монет": (lambda r: r["start_money"] / COIN, 0),
        "Опыт": (column("skill"), 2),
        "Машин": (column("machines"), 2),
        "Смен профессии": (column("career_changes"), 2),
    }
    contrasts = {}
    for name in ("base", "growth.none"):
        for good in made:
            for world in bots[name].values():
                workers = sorted((r for r in world[10].values() if r["profession"] == good), key=lambda r: -r["output"])
                for text, (value, _) in traits.items():
                    big, rest = workers[:10], workers[10:]
                    gap = mean([value(r) for r in big]) - mean([value(r) for r in rest]) if rest else 0
                    contrasts.setdefault((name, text, good), []).append(gap)
    rows = []
    for text, (_, digits) in traits.items():
        # Развитие выключено – машин и опыта нет, сравнивать нечего.
        for name in ("base", "growth.none"):
            if name != "base" and text in ("Опыт", "Машин"):
                continue
            rows.append([f"{text}, {title(name)}", *(show_gap(contrasts[name, text, good], zero, digits) for good in made)])
    table(["", *made], rows)
    print("\nСто самых богатых минус все остальные, конец 10-го года.")
    rows = []
    rich = {"Амбициозность": traits["Амбициозность"], "Решимость": traits["Решимость"], "Деньги на старте, монет": traits["Деньги на старте, монет"]}
    for text, (value, digits) in rich.items():
        cells = []
        for name in ("base", "growth.none"):
            gaps = []
            for world in bots[name].values():
                order = sorted(world[10].values(), key=lambda r: -r["money"])
                gaps.append(mean([value(r) for r in order[:100]]) - mean([value(r) for r in order[100:]]))
            cells.append(show_gap(gaps, zero, digits))
        rows.append([text, *cells])
    table(["", title("base"), title("growth.none")], rows)

    print("\n## Приносит ли амбициозность деньги, 3–10-й годы\n\nРазница групп внутри мира, монет, и насколько она изменилась от развития.")
    rows = []
    for text, key, digits in (("Деньги", "money", 0), ("Доход в день", "income", 2)):
        for a, b in ((5, 1), (4, 2)):
            gap = lambda name: [
                mean([r[f"ambition{a}_{key}"] - r[f"ambition{b}_{key}"] for r in rows if r["day"] > 2 * YEAR]) / COIN
                for rows in monthly[name].values()
            ]
            old, new = gap("growth.none"), gap("base")
            rows.append([f"{text}, группа {a} − {b}", *(show_gap(x, y, digits) for x, y in ((old, zero), (new, zero), (new, old)))])
    table(["", title("growth.none"), title("base"), "изменение"], rows)

    print("\n## Почти без дохода: за год меньше цены дневной еды в день, % ботов")
    rows = [[str(year), *(show(poor_share(name, year), 1, 100) for name in ("base", "growth.none"))] for year in years]
    table(["Год", title("base"), title("growth.none")], rows)
    print("\nКем они работают в конце 10-го года, ботов на мир.")
    rows = []
    for good in goods:
        cells = []
        for name in ("base", "growth.none"):
            poor = [sum(is_poor(name, s, r) and r["profession"] == good for r in w[10].values()) for s, w in bots[name].items()]
            all_of = [sum(r["profession"] == good for r in w[10].values()) for w in bots[name].values()]
            cells.append(f"{mean(poor):.0f} из {mean(all_of):.0f}")
        rows.append([good, *cells])
    table(["Профессия", title("base"), title("growth.none")], rows)
    print("\nЧто с ними через год, в среднем по 3–9-му годам, %.")
    rows = []
    for name in ("base", "growth.none"):
        shares = []
        for seed, world in bots[name].items():
            fates = [
                (is_poor(name, seed, world[year + 1][bot]), row["profession"] != world[year + 1][bot]["profession"])
                for year in range(3, 10)
                for bot, row in world[year].items()
                if is_poor(name, seed, row)
            ]
            shares.append([mean([f == want for f in fates]) for want in ((True, False), (True, True), (False, False), (False, True))] if fates else [0] * 4)
        rows.append([title(name), *(show(values, 0, 100) for values in zip(*shares))])
    table(["Мир", "Там же, без дохода", "Сменили дело, без дохода", "Там же, с доходом", "Сменили дело, с доходом"], rows)


def command_quality(args, config):
    """Качество: кто что делает и покупает, вернулись ли деньги в оборот и что даёт каждое правило."""
    args.only = "base,quality.no_,quality.neither,quality.stage_2b,quality.choice_only,quality.fast,quality.slow,quality.plain"
    args.seconds = None
    command_run(args, config)
    names = list(QUALITY_WORLDS)
    title = lambda name: QUALITY_WORLDS[name][0]
    monthly = {name: by_seed(read(args.out / f"{name}.csv")) for name in names}
    seeds = list(monthly["base"])
    goods = (*GOODS, "shows", "phones")
    fine_goods = ("clothes", "shows", "phones")
    russian = {"clothes": "Одежда", "shows": "Билеты", "phones": "Телефоны"}
    years = range(1, 11)
    column = lambda key: lambda r: r[key]
    zero = [0] * SEEDS

    # Сводка за год: мир -> (год, показатель) -> seed -> число.
    annual = {}
    for name in names:
        values = annual[name] = {}
        for row in read(args.out / f"{name}-quality.csv"):
            values.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]

    def yearly(name, value, year):
        """Среднее по месяцам года, отдельно для каждого seed."""
        result = []
        for rows in monthly[name].values():
            values = [value(r) for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR]
            result.append(mean([v for v in values if v is not None] or [0]))
        return result

    def of_year(name, key, year):
        """Показатель года по seed. Чего в мире не было, того в списке нет."""
        found = annual[name].get((year, key), {})
        return [found[seed] for seed in seeds if seed in found]

    def show(values, digits=2, scale=1):
        """Среднее и 95% интервал. Если показатель есть не во всех мирах, пишем, в скольких."""
        if len(values) < 3:
            return "–"
        error = statistics.stdev(values) / math.sqrt(len(values))
        # Степеней свободы меньше – множитель чуть больше.
        half = (T95 if len(values) == SEEDS else 1.96 + 2.5 / (len(values) - 1) + 3 / (len(values) - 1) ** 2) * error
        center = mean(values)
        note = "" if len(values) == SEEDS else f", миров {len(values)}"
        return f"{center * scale:.{digits}f} ({(center - half) * scale:.{digits}f}…{(center + half) * scale:.{digits}f}{note})"

    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.")
    print("\n## Критерии\n")
    text = (args.out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Выполнено", line)))

    print("\n## Качество проданного по годам: среднее, простейшая и лучшая десятая часть, их цены\n")
    rows = []
    for year in years:
        for good in fine_goods:
            if len(of_year("base", f"{good}_quality", year)) < SEEDS:
                continue
            cells = [mean(of_year("base", f"{good}_{key}", year)) for key in ("quality", "low_quality", "high_quality", "low_price", "high_price")]
            rows.append([str(year), russian[good], *(f"{v:.2f}" for v in cells[:3]), *(f"{v / COIN:.2f}" for v in cells[3:])])
    table(["Год", "Товар", "Среднее", "Простые", "Лучшие", "Цена простых, монет", "Цена лучших, монет"], rows)

    print("\n## Сколько мастеров продают 80%: всё / простое (качество до 2) / дорогое (от 4), и доля дорогого, %")
    rows = []
    for year in years:
        cells = []
        for good in fine_goods:
            part = [of_year("base", f"{good}_{key}", year) for key in ("makers", "simple_makers", "fine_makers", "fine_share")]
            cells.append(f"{mean(part[0]):.0f} / {mean(part[1]):.0f} / {mean(part[2]):.1f}, {mean(part[3]) * 100:.0f}%" if part[0] else "–")
        rows.append([str(year), *cells])
    table(["Год", *russian.values()], rows)
    print("\n10-й год с интервалами.")
    rows = [[russian[g], *(show(of_year("base", f"{g}_{key}", 10), d, s) for key, d, s in (("makers", 0, 1), ("simple_makers", 0, 1), ("fine_makers", 1, 1), ("simple_share", 0, 100), ("fine_share", 0, 100)))] for g in fine_goods]
    table(["Товар", "Все", "Простое", "Дорогое", "Доля простого, %", "Доля дорогого, %"], rows)

    print("\nВ скольких мирах из 20 за год продали хоть одну вещь качеством от 4.")
    rows = [[russian[g], *(str(sum(v > 0 for v in of_year("base", f"{g}_fine_share", y))) for y in range(3, 11))] for g in fine_goods]
    table(["Товар", *(f"{y}-й год" for y in range(3, 11))], rows)

    print("\n## Что покупает каждая пятая часть ботов по деньгам, 10-й год")
    for key, words, digits in (("quality", "Среднее качество", 2), ("price", "Средняя цена, монет", 2)):
        rows = [[russian[g], *(show(of_year("base", f"{g}_{key}_fifth{i}", 10), digits, 1 / COIN if key == "price" else 1) for i in GROUPS)] for g in fine_goods]
        print(f"\n{words}.")
        table(["", "Беднейшие", "2", "3", "4", "Богатейшие"], rows)
    rows = []
    for good in goods:
        cells = []
        for i in GROUPS:
            spent, whole = annual["base"].get((10, f"{good}_spent_fifth{i}"), {}), annual["base"][10, f"spent_fifth{i}"]
            cells.append(show([spent.get(seed, 0) / whole[seed] for seed in seeds], 1, 100))
        rows.append([good, *cells])
    whole = [sum(annual["base"][10, f"spent_fifth{i}"][seed] for i in GROUPS) for seed in seeds]
    rows.append(["доля всех трат мира", *(show([annual["base"][10, f"spent_fifth{i}"][s] / w for s, w in zip(seeds, whole)], 1, 100) for i in GROUPS)])
    print("\nНа что уходят покупки, % трат этой части.")
    table(["", "Беднейшие", "2", "3", "4", "Богатейшие"], rows)

    bots = {}
    for name in names:
        worlds = bots[name] = {}
        for row in read(args.out / f"{name}-bots.csv"):
            worlds.setdefault(row["seed"], {}).setdefault(int(row["year"]), []).append(row)
    def spending(name, good, groups):
        """Траты на товар в 10-м году, доля всех денег за день."""
        values, turnover = annual[name], of_year(name, "turnover", 10)
        whole = [sum(values[10, f"spent_fifth{i}"][seed] for i in GROUPS) for seed in seeds]
        part = [sum(values.get((10, f"{good}_spent_fifth{i}"), {}).get(seed, 0) for i in groups) for seed in seeds]
        return [t * p / w for t, p, w in zip(turnover, part, whole)]

    print("\n## Откуда прибавка трат, 10-й год, % всех денег за день")
    rows = []
    others = ("quality.no_quality", "quality.choice_only")
    for text, groups in (("богатейшие", GROUPS[-1:]), ("остальные", GROUPS[:-1])):
        for good in goods:
            base = spending("base", good, groups)
            rows.append([text, good, show(base, 4, 100), *(show_gap(base, spending(n, good, groups), 4, 100) for n in others)])
    table(["Кто", "Товар", "Всё включено", *(f"минус «{title(n)}»" for n in others)], rows)

    print("\n## Кто делает дорогое, конец 10-го года\n\nДесятая часть работников профессии с лучшим качеством минус остальные.")
    traits = {"Опыт": ("skill", 2), "Талант": ("talent", 3), "Амбициозность": ("ambition", 3), "Решимость": ("resolve", 3), "Машин": ("machines", 2), "Охват": ("reach", 0)}
    contrasts = {}
    for good in fine_goods:
        for world in bots["base"].values():
            workers = sorted((r for r in world[10] if r["profession"] == good), key=lambda r: -r["quality"])
            best = max(len(workers) // 10, 1)
            for text, (key, _) in traits.items():
                gap = mean([r[key] for r in workers[:best]]) - mean([r[key] for r in workers[best:]]) if len(workers) > 1 else 0
                contrasts.setdefault((text, good), []).append(gap)
    table(["", *russian.values()], [[text, *(show_gap(contrasts[text, g], zero, d) for g in fine_goods)] for text, (_, d) in traits.items()])
    print("\nРаботники по качеству того, что они делают, все миры вместе.")
    rows = []
    for good in fine_goods:
        for low, high in ((1, 1.01), (1.01, 2), (2, 4), (4, 11)):
            group = [r for w in bots["base"].values() for r in w[10] if r["profession"] == good and low <= r["quality"] < high]
            if group:
                rows.append([russian[good], f"{low}–{min(high, 10)}", f"{len(group) / SEEDS:.1f}", *(f"{mean([r[k] for r in group]) / s:.{d}f}" for k, s, d in (("income", COIN, 1), ("skill", 1, 2), ("machines", 1, 1), ("reach", 1, 0)))])
    table(["Товар", "Качество", "Ботов на мир", "Доход, монет в день", "Опыт", "Машин", "Охват"], rows)

    is_poor = {}
    for name in names:
        food = {year: dict(zip(seeds, yearly(name, column("food_price"), year))) for year in years}
        is_poor[name] = {year: [mean([r["income"] < food[year][seed] for r in bots[name][seed][year]]) for seed in seeds] for year in years}
    metrics = {
        "Тратят за день, % денег": (lambda n, y: of_year(n, "turnover", y), 3, 100),
        "Джини": (lambda n, y: yearly(n, column("money_gini"), y), 3, 1),
        "У богатых 10%, % денег": (lambda n, y: yearly(n, column("top10_money_share"), y), 1, 100),
        "Голодных, %": (lambda n, y: yearly(n, column("hungry_share"), y), 2, 100),
        "Почти без дохода, %": (lambda n, y: is_poor[n][y], 1, 100),
        "Телефон есть, ботов": (lambda n, y: yearly(n, column("phone_owners"), y), 0, 1),
    }
    print("\n## По годам: всё включено / без качества")
    rows = [[str(y), *(" / ".join(f"{mean(value(n, y)) * s:.{d}f}" for n in ("base", "quality.no_quality")) for value, d, s in metrics.values())] for y in years]
    table(["Год", *metrics], rows)
    print("\nВсё включено минус без качества.")
    rows = [[str(y), *(show_gap(value("base", y), value("quality.no_quality", y), d, s) for value, d, s in metrics.values())] for y in years]
    table(["Год", *metrics], rows)

    print("\n## Телефоны, которые сменили целыми\n")
    rows = []
    for year in range(3, 11):
        sold = of_year("base", "phones_sold", year)
        replaced = of_year("base", "phones_replaced", year)
        rows.append([str(year), show(sold, 0), show(replaced, 0), show([a / b for a, b in zip(replaced, sold)], 0, 100)])
    table(["Год", "Куплено", "Из них на смену целому", "%"], rows)

    print("\n## Вклад каждого правила, 10-й год: значение и разница с миром «всё включено»")
    halls = {
        "Голодных в среднем за годы 2–10, %": (lambda n, y: [mean(v) for v in zip(*(yearly(n, column("hungry_share"), i) for i in range(2, 11)))], 2, 100),
        "Мест в самом большом зале": (lambda n, y: yearly(n, column("largest_hall"), y), 0, 1),
        "Зрителей в день у лучшего артиста": (lambda n, y: yearly(n, column("largest_audience"), y), 0, 1),
        "Билетов в год": (lambda n, y: of_year(n, "shows_sold", y), 0, 1),
        "Одежды в год": (lambda n, y: of_year(n, "clothes_sold", y), 0, 1),
        "Телефонов в год": (lambda n, y: of_year(n, "phones_sold", y), 0, 1),
    }
    if "clothes_quality" in {key for _, key in annual["base"]}:
        halls |= {f"Качество, {russian[g].lower()}": (lambda n, y, g=g: of_year(n, f"{g}_quality", y) or [1] * SEEDS, 2, 1) for g in fine_goods}
    rows = []
    for text, (value, d, s) in (metrics | halls).items():
        base = value("base", 10)
        cells = [f"{mean(value(n, 10)) * s:.{d}f}: {show_gap(value(n, 10), base, d, s)}" for n in names[1:]]
        rows.append([text, show(base, d, s), *cells])
    table(["", *map(title, names)], rows)

    print("\n## Правка голода в мире этапа 2б, голодных, %")
    hungry = lambda name, year: yearly(name, column("hungry_share"), year)
    table(["Год", "Этап 2б", "С правкой", "С правкой минус без неё"], [[str(y), show(hungry("quality.stage_2b", y), 2, 100), show(hungry("quality.neither", y), 2, 100), show_gap(hungry("quality.neither", y), hungry("quality.stage_2b", y), 2, 100)] for y in range(2, 11)])

    print("\n## Почему падают цены: к миру без качества, концертов и развития\n\nУровень цен = траты / продажи в ценах базового года того мира.")
    base_year = {good: 5 if good == "phones" else 2 for good in goods}
    prices = {good: yearly("quality.plain", column(f"{good}_price"), base_year[good]) for good in goods}

    def volume(name, year):
        parts = [[v * p for v, p in zip(yearly(name, column(f"{g}_sales"), year), prices[g])] for g in goods]
        return [sum(values) for values in zip(*parts)]

    rows = []
    for name in ("base", "quality.neither"):
        for year in (2, 3, 5, 8, 10):
            spent = [a / b for a, b in zip(of_year(name, "turnover", year), of_year("quality.plain", "turnover", year))]
            sold = [a / b for a, b in zip(volume(name, year), volume("quality.plain", year))]
            rows.append([title(name), str(year), *(f"×{statistics.geometric_mean(v):.2f}" for v in (spent, sold, [a / b for a, b in zip(spent, sold)]))])
    table(["Мир", "Год", "Траты", "Продажи", "Уровень цен"], rows)


def command_money(args, config):
    """Почему деньги скапливаются: на что тратят богатые, что их держит и что меняет каждое правило."""
    args.only, args.seconds = ",".join(MONEY_WORLDS), None
    command_run(args, config)
    for name in LONG_WORLDS:
        path = args.out / f"{name}-long.csv"
        if not path.exists():
            command = [args.binary, "--config", args.out / f"{name}.toml", "--years", "30", "--seeds", str(SEEDS), "--csv", path]
            subprocess.run(command, check=True, capture_output=True)
    title = lambda name: MONEY_WORLDS[name][0]
    goods = (*GOODS, "shows", "phones")
    monthly = {name: by_seed(read(args.out / f"{name}.csv")) for name in MONEY_WORLDS}
    long = {name: by_seed(read(args.out / f"{name}-long.csv")) for name in LONG_WORLDS}
    annual = {}
    for name in MONEY_WORLDS:
        for row in read(args.out / f"{name}-quality.csv"):
            annual.setdefault((name, int(row["year"]), row["name"]), []).append(row["value"])
        for row in read(args.out / f"{name}-wealth.csv"):
            annual.setdefault((name, int(row["year"]), row["group"], row["name"]), []).append(row["value"])

    def yearly(worlds, key, year):
        """Среднее по месяцам года, отдельно для каждого seed."""
        return [mean([r[key] for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR and r[key] is not None] or [0]) for rows in worlds.values()]

    def level(values, digits, scale=1):
        center, half, _ = interval([value * scale for value in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})"

    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.")
    print("\n## Критерии\n")
    text = (args.out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))

    print("\n## Богатейшая десятая часть и остальные\n\nДеньги, покупки и продажи – в % всех денег за день. «Своё» взято у себя без оплаты.")
    shown = {
        "Денег, % всех": (("money",), 1, 100), "Портных, %": (("tailors",), 0, 100),
        "Покупают": (tuple(f"bought_{g}" for g in goods), 3, 100), "из них одежду": (("bought_clothes",), 3, 100),
        "Берут своё": (tuple(f"own_{g}" for g in goods), 3, 100),
        "Продают": (tuple(f"sold_{g}" for g in goods), 3, 100), "из них богатым": (("sold_to_rich",), 3, 100),
        "Бюджет израсходован, %": (("budget_used",), 0, 100), "Гардероб полон, %": (("wardrobe",), 0, 100),
        "Качество гардероба": (("wardrobe_quality",), 2, 1),
        "Держит бюджет, %": (("held_by_budget",), 0, 100), "полный гардероб, %": (("held_by_full_wardrobe",), 0, 100),
        "цена, %": (("held_by_price",), 0, 100), "нет подходящего, %": (("held_by_offers",), 0, 100),
    }
    for name in ("money.stage_2c", "base"):
        for group, words in (("rich", "богатейшие 10%"), ("others", "остальные")):
            print(f"\n{title(name).capitalize()}, {words}.")
            rows = [[str(year), *(f"{sum(mean(annual[name, year, group, key]) for key in keys) * scale:.{digits}f}" for keys, digits, scale in shown.values())] for year in (1, 2, 3, 5, 7, 10)]
            table(["Год", *shown], rows)

    metrics = {
        "Тратят за день, % денег": (lambda n, y: annual[n, y, "turnover"], 3, 100),
        "У богатых 10%, % денег": (lambda n, y: yearly(monthly[n], "top10_money_share", y), 1, 100),
        "Голодных, %": (lambda n, y: yearly(monthly[n], "hungry_share", y), 2, 100),
        "Качество одежды": (lambda n, y: annual[n, y, "clothes_quality"], 2, 1),
        "Качество телефонов": (lambda n, y: annual[n, y, "phones_quality"], 2, 1),
        "Одежды в год": (lambda n, y: annual[n, y, "clothes_sold"], 0, 1),
        "Богатые тратят бюджета, %": (lambda n, y: annual[n, y, "rich", "budget_used"], 1, 100),
    }
    def compare(base, names, years):
        for year in years:
            print(f"\n{year}-й год: значение и разница с миром «{title(base)}».")
            rows = []
            for text, (value, d, s) in metrics.items():
                old = value(base, year)
                rows.append([text, level(old, d, s), *(f"{mean(value(n, year)) * s:.{d}f}: {show_gap(value(n, year), old, d, s)}" for n in names)])
            table(["", title(base), *map(title, names)], rows)

    print("\n## Три предположения на правилах этапа 2в")
    compare("money.stage_2c", ("money.budget", "money.wardrobe", "money.slow_wardrobe", "money.renewal", "money.step", "base"), (3, 5, 10))
    print("\n## От чего зависит итоговый мир")
    compare("base", ("money.no_need_floor", "money.step_double", "money.base_budget"), (5, 10))

    print("\n## Тридцать лет: значение и разница с миром «всё включено»")
    late = {"Тратят за день, % денег": ("turnover", 3, 100), "У богатых 10%, % денег": ("top10_money_share", 1, 100), "Голодных, %": ("hungry_share", 2, 100)}
    for text, (key, d, s) in late.items():
        rows = []
        for year in (5, 10, 15, 20, 25, 30):
            base = yearly(long["base"], key, year)
            rows.append([str(year), level(base, d, s), *(f"{mean(yearly(long[n], key, year)) * s:.{d}f}: {show_gap(yearly(long[n], key, year), base, d, s)}" for n in list(LONG_WORLDS)[1:])])
        print(f"\n{text}.")
        table(["Год", *LONG_WORLDS.values()], rows)
    print("\nСамая низкая цена дня в конце месяца за 30 лет по всем мирам, минимальных единиц, и в скольких мирах она ниже 2.")
    rows = []
    for name, words in LONG_WORLDS.items():
        lows = {g: [min(r[f"{g}_price"] for r in rows if r["day"] and r[f"{g}_price"] is not None) for rows in long[name].values()] for g in goods}
        rows.append([words, *(f"{min(low):.1f}, {sum(v < 2 for v in low)}" for low in lows.values())])
    table(["Мир", *goods], rows)
    print("\nСредние цены по годам, монет.")
    table(["Год", *goods], [[str(y), *(f"{mean(yearly(long['base'], f'{g}_price', y)) / COIN:.4g}" for g in goods)] for y in (2, 5, 10, 15, 20, 25, 30)])


def command_home(args, config):
    """Дом и мебель: чьи деньги они привели в движение, где живут бедные и богатые и что будет за 30 лет."""
    args.only, args.seconds = None, None
    command_run(args, config)
    for name, (_, changes) in LONG_HOME_WORLDS.items():
        path = args.out / f"{name}-long.csv"
        if not path.exists():
            world = args.out / f"{name}.toml"
            world.write_text(to_toml(changed(config, changes)))
            command = [args.binary, "--config", world, "--years", "30", "--seeds", str(SEEDS)]
            command += ["--quality-csv", args.out / f"{name}-long-quality.csv", "--wealth-csv", args.out / f"{name}-long-wealth.csv", "--csv", path]
            subprocess.run(command, check=True, capture_output=True)
    title = lambda name: (HOME_WORLDS.get(name) or LONG_HOME_WORLDS[name])[0]
    goods = (*GOODS, "shows", "phones", "housing", "furniture")
    words = ("Еда", "Одежда", "Инструменты", "Билеты", "Телефоны", "Дом", "Мебель")

    def annual(name, suffix=""):
        """Годовые показатели: ключ – год и имя, у богатых и остальных ещё и группа."""
        found = {}
        for row in read(args.out / f"{name}{suffix}-quality.csv"):
            found.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]
        for row in read(args.out / f"{name}{suffix}-wealth.csv"):
            found.setdefault((int(row["year"]), row["group"], row["name"]), {})[row["seed"]] = row["value"]
        # Без записи товар в этом году не покупали.
        seeds = sorted(found[1, "turnover"])
        return lambda *key: [found.get(key, {}).get(seed) or 0 for seed in seeds]

    ten = {name: annual(name) for name in HOME_WORLDS}
    long = {name: annual(name, "-long") for name in LONG_HOME_WORLDS}
    monthly = {name: by_seed(read(args.out / f"{name}.csv")) for name in HOME_WORLDS}
    long_monthly = {name: by_seed(read(args.out / f"{name}-long.csv")) for name in LONG_HOME_WORLDS}

    def yearly(worlds, key, year):
        """Среднее по месяцам года, отдельно для каждого seed."""
        return [mean([r[key] for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR and r[key] is not None] or [0]) for rows in worlds.values()]

    def level(values, digits, scale=1):
        center, half, _ = interval([value * scale for value in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})"

    def spending(world, kind, groups, good, year):
        """Траты групп на товар, % всех денег за день."""
        return [sum(values) * 100 for values in zip(*(world(year, group, f"{kind}_{good}") for group in groups))]

    everyone = ("rich", "others")
    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.")
    print("\n## Критерии\n")
    text = (args.out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))

    metrics = {
        "Тратят за день, % денег": (lambda n, y: ten[n](y, "turnover"), 3, 100),
        "У богатых 10%, % денег": (lambda n, y: yearly(monthly[n], "top10_money_share", y), 1, 100),
        "Джини": (lambda n, y: yearly(monthly[n], "money_gini", y), 3, 1),
        "Голодных, %": (lambda n, y: yearly(monthly[n], "hungry_share", y), 2, 100),
        "Дом беднейшей пятой части, обычных": (lambda n, y: ten[n](y, "home_fifth1"), 2, 1),
        "Дом богатейшей пятой части, обычных": (lambda n, y: ten[n](y, "home_fifth5"), 2, 1),
        "Одежды в год": (lambda n, y: ten[n](y, "clothes_sold"), 0, 1),
        "Телефонов в год": (lambda n, y: ten[n](y, "phones_sold"), 0, 1),
    }
    for names in (("home.no_furniture", "home.neither", "home.stage_2c1", "home.no_leftover_floor"), ("home.worth_half", "home.worth_double", "home.wear_half", "home.wear_double", "home.furniture_half")):
        for year in (5, 10):
            print(f"\n{year}-й год: значение и разница с миром «{title('base')}».")
            rows = []
            for text, (value, d, s) in metrics.items():
                old = value("base", year)
                rows.append([text, level(old, d, s), *(f"{mean(value(n, year)) * s:.{d}f}: {show_gap(value(n, year), old, d, s)}" for n in names)])
            table(["", title("base"), *map(title, names)], rows)

    print("\n## Чьи деньги пришли строителям и столярам\n\nТраты по товарам, % всех денег за день, и разница с миром без дома и мебели.")
    for year in (3, 5, 10):
        rows = []
        for good, word in zip(goods, words):
            for_world = {n: spending(ten[n], "bought", everyone, good, year) for n in ("home.neither", "home.no_furniture", "base")}
            old = for_world["home.neither"]
            rows.append([word, f"{mean(old):.3f}", *(f"{mean(for_world[n]):.3f}: {show_gap(for_world[n], old, 3)}" for n in ("home.no_furniture", "base"))])
        print(f"\n{year}-й год.")
        table(["Товар", title("home.neither"), title("home.no_furniture"), title("base")], rows)

    worth, wear = config["housing"]["worth"], config["housing"]["yearly_wear"]
    print("\n## Почему строителям платят больше, чем стоит ремонт\n\nБот строит до размера `worth * деньги / цена`. В расчёте дом догоняет падение цены: `worth * (износ + падение цены)`. % всех денег за день.")
    rows = []
    for year in (3, 5, 10, 15, 20, 25, 30):
        price = [mean(yearly(long_monthly["base"], "housing_price", y)) for y in (year - 1, year)]
        fall = math.log(price[0] / price[1])
        paid = mean(spending(long["base"], "bought", everyone, "housing", year))
        rows.append([str(year), f"{fall * 100:.1f}", *(f"{worth * share / YEAR * 100:.3f}" for share in (wear, wear + fall)), f"{paid:.3f}"])
    table(["Год", "Падение цены за год, %", "Только ремонт", "Расчёт", "На деле"], rows)

    print("\n## На что тратит богатейшая десятая часть и что её держит\n\nТраты – % всех денег за день. «Своё» взято у себя без оплаты.")
    shown = {
        "Денег, % всех": (("money",), 1, 100),
        "Покупают": (tuple(f"bought_{g}" for g in goods), 3, 100),
        **{f"{word.lower()}": ((f"bought_{good}",), 3, 100) for good, word in zip(goods, words)},
        "Берут своё": (tuple(f"own_{g}" for g in goods), 3, 100),
        "Продают": (tuple(f"sold_{g}" for g in goods), 3, 100), "из них богатым": (("sold_to_rich",), 3, 100),
        "Бюджет израсходован, %": (("budget_used",), 0, 100), "Гардероб полон, %": (("wardrobe",), 0, 100),
        "Качество гардероба": (("wardrobe_quality",), 2, 1),
        "Держит бюджет, %": (("held_by_budget",), 0, 100), "полный гардероб, %": (("held_by_full_wardrobe",), 0, 100),
        "цена, %": (("held_by_price",), 0, 100), "нет подходящего, %": (("held_by_offers",), 0, 100),
    }
    for name in ("home.neither", "base"):
        for group, who in (("rich", "богатейшие 10%"), ("others", "остальные")):
            print(f"\n{title(name).capitalize()}, {who}.")
            rows = [[str(year), *(f"{sum(mean(ten[name](year, group, key)) for key in keys) * scale:.{digits}f}" for keys, digits, scale in shown.values())] for year in (1, 2, 3, 5, 7, 10)]
            table(["Год", *shown], rows)

    print("\n## Дома и мебель по пятым частям ботов, от бедных к богатым\n\nДом – в обычных домах, мебель – штук, качество – у кого она есть.")
    rows = []
    for year in (1, 3, 5, 10, 20, 30):
        for key, word, d in (("home", "дом", 2), ("furniture", "мебель", 1), ("furniture_quality", "качество мебели", 2)):
            rows.append([str(year), word, *(f"{mean(long['base'](year, f'{key}_fifth{i}')):.{d}f}" for i in GROUPS)])
    table(["Год", "", "1", "2", "3", "4", "5"], rows)

    years = (5, 10, 15, 20, 25, 30)
    print("\n## Тридцать лет: значение и разница с миром «всё включено»")
    late = {"Тратят за день, % денег": ("turnover", 3, 100), "У богатых 10%, % денег": ("top10_money_share", 1, 100), "Джини": ("money_gini", 3, 1), "Голодных, %": ("hungry_share", 2, 100)}
    for text, (key, d, s) in late.items():
        rows = []
        for year in years:
            base = yearly(long_monthly["base"], key, year)
            rows.append([str(year), level(base, d, s), *(f"{mean(yearly(long_monthly[n], key, year)) * s:.{d}f}: {show_gap(yearly(long_monthly[n], key, year), base, d, s)}" for n in list(LONG_HOME_WORLDS)[1:])])
        print(f"\n{text}.")
        table(["Год", *map(title, LONG_HOME_WORLDS)], rows)
    for name in ("base", "home.neither"):
        print(f"\nСредние цены по годам, монет, {title(name)}.")
        table(["Год", *words], [[str(y), *(f"{mean(yearly(long_monthly[name], f'{g}_price', y)) / COIN:.4g}" for g in goods)] for y in (2, *years)])
    print("\nСколько ботов в каждой профессии, всё включено.")
    table(["Год", *words], [[str(y), *(f"{mean(yearly(long_monthly['base'], f'{g}_workers', y)):.0f}" for g in goods)] for y in (1, 2, *years)])
    print("\nСамая низкая цена месяца за 30 лет по всем мирам, минимальных единиц.")
    rows = []
    for name in LONG_HOME_WORLDS:
        lows = [min((r[f"{g}_price"] for rows in long_monthly[name].values() for r in rows if r["day"] and r[f"{g}_price"] is not None), default=None) for g in goods]
        rows.append([title(name), *("–" if low is None else f"{low:.0f}" for low in lows)])
    table(["Мир", *words], rows)

    print("\n## Кому платят богатые: обновление гардероба и скопление денег\n\nДоли – от всех покупок богатейшей десятой части за год. Последний столбец – остались в ней с прошлого года.")
    shown = {
        "Денег у 10%, %": (lambda w, y: w(y, "rich", "money"), 1, 100), "Денег у 1%, %": (lambda w, y: w(y, "rich", "hundredth"), 1, 100),
        "Мастеров на 80%": (lambda w, y: w(y, "rich", "sellers_main"), 0, 1), "Первому, %": (lambda w, y: w(y, "rich", "sellers_first"), 1, 100),
        "Самим богатым, %": (lambda w, y: w(y, "rich", "sellers_rich"), 1, 100),
        "Портным, %": (lambda w, y: w(y, "rich", "sellers_clothes"), 1, 100), "Инструментальщикам, %": (lambda w, y: w(y, "rich", "sellers_tools"), 1, 100),
        "Бюджет израсходован, %": (lambda w, y: w(y, "rich", "budget_used"), 1, 100), "Качество гардероба": (lambda w, y: w(y, "rich", "wardrobe_quality"), 2, 1),
        "Приток денег, % всех в день": (lambda w, y: w(y, "rich", "inflow"), 4, 100), "Остались, %": (lambda w, y: w(y, "rich", "stayed"), 1, 100),
    }
    for name in ("home.stage_2c1", "home.no_renewal", "base"):
        print(f"\n{title(name).capitalize()}.")
        table(["Год", *shown], [[str(y), *(f"{mean(value(long[name], y)) * s:.{d}f}" for value, d, s in shown.values())] for y in (3, *years)])
    print(f"\nРазница: {title('home.stage_2c1')} минус он же без обновления гардероба.")
    table(["Год", *shown], [[str(y), *(show_gap(value(long["home.stage_2c1"], y), value(long["home.no_renewal"], y), d, s) for value, d, s in shown.values())] for y in (3, *years)])


def ranks_split(rows, key, parts):
    """Делит ботов одного мира на равные части по возрастанию `key`."""
    order = sorted(rows, key=lambda row: row[key])
    return [order[i * len(order) // parts:(i + 1) * len(order) // parts] for i in range(parts)]


def slopes(rows, target, sources):
    """Множественная регрессия в стандартных отклонениях: на сколько меняется `target`, когда источник больше на одно."""
    columns = []
    for value in (*sources, target):
        values = [value(row) for row in rows]
        center, spread = mean(values), statistics.pstdev(values) or 1
        columns.append([(v - center) / spread for v in values])
    product = lambda a, b: math.fsum(x * y for x, y in zip(a, b)) / len(rows)
    *xs, y = columns
    system = [[product(a, b) for b in xs] + [product(a, y)] for a in xs]
    for i, pivot in enumerate(system):
        pivot[:] = [value / pivot[i] for value in pivot]
        for j, row in enumerate(system):
            if j != i:
                row[:] = [value - row[i] * p for value, p in zip(row, pivot)]
    return [row[-1] for row in system]


def command_care(args, config):
    """Врач, учитель, запас и потолок: что меняет каждое правило, кто на каком уровне живёт и почему."""
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes() + str(config["seed"]).encode()).hexdigest()
    if (out / "stamp.txt").exists() and (out / "stamp.txt").read_text() != stamp:
        sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
    (out / "stamp.txt").write_text(stamp)
    worlds = CARE_WORLDS | CARE_NUMBERS
    for name, (_, changes) in worlds.items():
        path = out / f"{name}.toml"
        path.write_text(to_toml(changed(config, changes)))
        files = ["--csv", out / f"{name}.csv", "--quality-csv", out / f"{name}-quality.csv"]
        jobs = {f"{name}.csv": ["--years", "30" if name in CARE_WORLDS else "10", "--seeds", str(SEEDS), *files]}
        if name == "base":
            jobs = {"base.txt": ["--check"], "base-bots.csv": ["--seeds", str(SEEDS), "--bots-csv", out / "base-bots.csv"], **jobs}
        for result, options in jobs.items():
            if not (out / result).exists():
                done = subprocess.run([args.binary, "--config", path, *options], capture_output=True, text=True)
                if done.returncode and result != "base.txt":
                    sys.exit(f"{name}: {done.stderr or done.stdout}")
                if result == "base.txt":
                    (out / result).write_text(done.stdout + done.stderr)
                print(f"{result}: готово", file=sys.stderr, flush=True)
    title = lambda name: worlds[name][0]
    goods = (*GOODS, "shows", "phones", "housing", "furniture", "medicine", "lessons")
    words = ("Еда", "Одежда", "Инструменты", "Билеты", "Телефоны", "Дом", "Мебель", "Врачи", "Учителя")
    annual, monthly = {}, {}
    for name in worlds:
        found = annual[name] = {}
        for row in read(out / f"{name}-quality.csv"):
            found.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]
        monthly[name] = by_seed(read(out / f"{name}.csv"))
    seeds = list(monthly["base"])

    def once(name, year, key):
        """Годовой показатель каждого мира. Нет записи – в этом году такого не было."""
        return [annual[name].get((year, key), {}).get(seed) or 0 for seed in seeds]

    def yearly(name, year, key):
        """Среднее по месяцам года."""
        return [mean([r[key] or 0 for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR]) for rows in monthly[name].values()]

    def level(values, digits, scale=1):
        center, half, _ = interval([value * scale for value in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})"

    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.\n\n## Критерии\n")
    text = (out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))
    prices = {good: mean(yearly("base", 5, f"{good}_price")) for good in goods}
    # Время врачей и учителей продают не всё, поэтому считаем проданное.
    made = lambda n, y: [sum(v) / COIN for v in zip(*([p * x for x in yearly(n, y, f"{g}_sales")] for g, p in prices.items() if g not in ("medicine", "lessons")))]
    metrics = {
        "Тратят за день, % денег": (lambda n, y: yearly(n, y, "turnover"), 3, 100),
        "У богатых 10%, % денег": (lambda n, y: yearly(n, y, "top10_money_share"), 1, 100),
        "Джини": (lambda n, y: yearly(n, y, "money_gini"), 3, 1),
        "Голодных, %": (lambda n, y: yearly(n, y, "hungry_share"), 2, 100),
        "Продано за месяц кроме услуг врача и учителя, тыс. монет в ценах 5-го года": (made, 1, 0.001),
        "Средний опыт": (lambda n, y: once(n, y, "skill"), 3, 1),
        "Уровень жизни": (lambda n, y: once(n, y, "level"), 2, 1),
        "Верхняя десятая минус нижняя, уровень": (lambda n, y: [a - b for a, b in zip(once(n, y, "highest_level"), once(n, y, "lowest_level"))], 2, 1),
        "Есть всё, чего хотят, % ботов": (lambda n, y: once(n, y, "content"), 1, 100),
        "С телефоном у беднейших 20%, %": (lambda n, y: once(n, y, "phone_owners_fifth1"), 1, 100),
        "Дом беднейших 20%, обычных": (lambda n, y: once(n, y, "home_fifth1"), 2, 1),
        "Дом богатейших 20%, обычных": (lambda n, y: once(n, y, "home_fifth5"), 0, 1),
        "Мебели у беднейших 20%, штук": (lambda n, y: once(n, y, "furniture_fifth1"), 1, 1),
        "Мебели у богатейших 20%, штук": (lambda n, y: once(n, y, "furniture_fifth5"), 0, 1),
        "Билетов в месяц": (lambda n, y: yearly(n, y, "shows_sales"), 0, 1),
        "Цена еды, монет": (lambda n, y: yearly(n, y, "food_price"), 4, 1 / COIN),
    }
    for names, years in ((list(CARE_WORLDS)[1:], (10, 30)), (list(CARE_NUMBERS), (10,))):
        for year in years:
            print(f"\n## {year}-й год: значение и разница с миром «{title('base')}»\n")
            rows = []
            for word, (value, d, s) in metrics.items():
                old = value("base", year)
                rows.append([word, level(old, d, s), *(f"{mean(value(n, year)) * s:.{d}f}: {show_gap(value(n, year), old, d, s)}" for n in names)])
            table(["", title("base"), *map(title, names)], rows)

    years = (1, 2, 3, 5, 10, 15, 20, 25, 30)
    late = {"Тратят за день, % денег": ("turnover", 3, 100), "У богатых 10%, % денег": ("top10_money_share", 1, 100), "Джини": ("money_gini", 3, 1), "Голодных, %": ("hungry_share", 2, 100)}
    print("\n## Тридцать лет, всё включено и этап 2д.1\n")
    table(["Год", *(f"{word}, {who}" for word in late for who in ("сейчас", "2д.1"))], [[str(y), *(f"{mean(yearly(n, y, key)) * s:.{d}f}" for key, d, s in late.values() for n in ("base", "care.stage_2d1"))] for y in years])
    print("\nТраты на товар, % всех денег за день.\n")
    supply = {seed: rows[0]["money_supply"] for seed, rows in monthly["base"].items()}
    spent = lambda n, y, g: mean([sum(values) / supply[seed] / YEAR * 100 for seed, *values in zip(seeds, *(once(n, y, f"{g}_spent_fifth{i}") for i in GROUPS))])
    table(["Год", *words], [[str(y), *(f"{spent('base', y, g):.3f}" for g in goods)] for y in years])
    print("\nСредние цены, монет.\n")
    table(["Год", *words], [[str(y), *(f"{mean(yearly('base', y, f'{g}_price')) / COIN:.3g}" for g in goods)] for y in years])
    print("\nСколько ботов в каждой профессии.\n")
    table(["Год", *words], [[str(y), *(f"{mean(yearly('base', y, f'{g}_workers')):.0f}" for g in goods)] for y in years])
    print("\n## Болезни по пятым частям ботов, от бедных к богатым\n\nТяжесть – средняя за год. Из-за болезни пропадает её половина в рабочих днях.\n")
    rows = []
    for y in (1, 3, 5, 10, 20, 30):
        rows.append([str(y), "тяжесть, %", *(f"{mean(once('base', y, f'illness_fifth{i}')) * 100:.2f}" for i in GROUPS)])
        rows.append([str(y), "сняли врачи, %", *(f"{mean(once('base', y, f'cured_fifth{i}')) * 100:.0f}" for i in GROUPS)])
    table(["Год", "", "1", "2", "3", "4", "5"], rows)

    bots = {}
    for row in read(out / "base-bots.csv"):
        bots.setdefault((row["seed"], int(row["year"])), []).append(row)
    worlds_at = lambda year: [bots[seed, year] for seed in seeds]
    wealth = lambda row: math.log(row["money"] + COIN / 100)
    print("\n## От чего зависит уровень жизни\n\nНа сколько своих разбросов меняется уровень, когда причина больше на один разброс, а остальные те же.\n")
    sources = {"Потолок": lambda r: r["ceiling"], "Деньги (логарифм)": wealth, "Завистливость": lambda r: r["envy"], "Бережливость": lambda r: r["frugality"]}
    rows = []
    for year in (3, 5, 10):
        found = [slopes(world, lambda r: r["level"], sources.values()) for world in worlds_at(year)]
        rows.append([str(year), *(level(values, 2) for values in zip(*found))])
    table(["Год", *sources], rows)
    print("\nСредний уровень в 10-м году: по третям потолка (строки) и денег (столбцы). В скобках – доля тех, у кого есть всё, чего он хочет.\n")
    cells = [[[], [], []] for _ in range(3)]
    for world in worlds_at(10):
        rich = {id(row): i for i, part in enumerate(ranks_split(world, "money", 3)) for row in part}
        for i, part in enumerate(ranks_split(world, "ceiling", 3)):
            for row in part:
                cells[i][rich[id(row)]].append(row)
    table(["Потолок", "бедные", "средние", "богатые"], [[word, *(f"{mean([r['level'] for r in cell]):.2f} ({mean([r['content'] for r in cell]) * 100:.0f}%)" for cell in line)] for word, line in zip(("низкий", "средний", "высокий"), cells)])

    print("\n## Поднимает ли зависть желания\n\nНа сколько желаемый уровень выше своего потолка, по третям завистливости.\n")
    thirds = lambda key, value, year: [[mean([value(r) for r in part]) for part in ranks_split(world, key, 3)] for world in worlds_at(year)]
    rows = []
    for year in (3, 5, 10):
        found = thirds("envy", lambda r: r["desired"] - r["ceiling"], year)
        rows.append([str(year), *(f"{mean(values):.2f}" for values in zip(*found)), show_gap([w[2] for w in found], [w[0] for w in found], 2)])
    table(["Год", "независтливые", "средние", "завистливые", "крайние"], rows)

    print("\n## Бережливость\n\nПо третям, от расточительных к бережливым. Запас – на сколько месяцев обычной жизни хватит денег, медиана. Деньги – к среднему по миру.\n")
    rows = []
    for year in (1, 2, 3, 5, 10):
        months = [[statistics.median([r["money"] / r["essential_spending"] / 30 for r in part if r["essential_spending"]]) for part in ranks_split(world, "frugality", 3)] for world in worlds_at(year)]
        money = [[mean([r["money"] for r in part]) / mean([r["money"] for r in world]) for part in ranks_split(world, "frugality", 3)] for world in worlds_at(year)]
        closed = thirds("frugality", lambda r: float(r["reserve"] >= 1), year)
        rows.append([str(year), *(f"{mean(values):.1f}" for values in zip(*months)), *(f"{mean(values) * 100:.0f}" for values in zip(*closed)), *(f"{mean(values):.2f}" for values in zip(*money)), show_gap([w[2] for w in money], [w[0] for w in money], 2)])
    table(["Год", "Запас 1", "2", "3", "Запас полон, % 1", "2", "3", "Деньги 1", "2", "3", "Деньги, крайние"], rows)

    print("\nЧто меняет бережливость: связь с чертой в каждом мире, от -1 до 1.\n")
    kinds = {"Деньги": lambda r: r["money"], "Телефон": lambda r: float(bool(r["phone_quality"])), "Мебель": lambda r: r["furniture"], "Уроки": lambda r: r["lessons"], "Уровень": lambda r: r["level"]}
    rows = []
    for year in (3, 5, 10):
        rows.append([str(year), *(level([slopes(world, value, [lambda r: r["frugality"]])[0] for world in worlds_at(year)], 3) for value in kinds.values())])
    table(["Год", *kinds], rows)

    print("\n## Кто берёт уроки\n\nУроков на бота за год.\n")
    rows = []
    for year in (1, 2, 3, 5, 10):
        fifths = [[mean([r["lessons"] for r in part]) for part in ranks_split(world, "money", 5)] for world in worlds_at(year)]
        novices = [[mean([r["lessons"] for r in part] or [0]) for part in ([r for r in world if r["skill"] < 0.5], [r for r in world if 0.5 <= r["skill"] < 0.9], [r for r in world if r["skill"] >= 0.9])] for world in worlds_at(year)]
        rows.append([str(year), *(f"{mean(v):.1f}" for v in zip(*fifths)), *(f"{mean(v):.1f}" for v in zip(*novices))])
    table(["Год", "беднейшие 20%", "2", "3", "4", "богатейшие 20%", "опыт до 0,5", "0,5–0,9", "от 0,9"], rows)
    print("\nВесь мир с уроками и без: сколько продано кроме услуг врача и учителя, тыс. монет за месяц в ценах 5-го года, и сколько ботов учит.\n")
    rows = []
    for year in (1, 2, 3, 5, 10, 20, 30):
        now, old = made("base", year), made("care.no_lessons", year)
        rows.append([str(year), f"{mean(now) / 1000:.1f}", f"{mean(old) / 1000:.1f}", show_gap(now, old, 1, 0.001), f"{mean(yearly('base', year, 'lessons_workers')):.0f}"])
    table(["Год", "с уроками", "без", "разница", "учителей"], rows)
    print("\nОкупаются ли: на сколько за следующий год вырос доход у тех, кто взял на один урок больше, при том же деле и близком опыте, к цене урока. Больше 1 – окупился за год. Это наблюдение, а не опыт: берут уроки не случайные боты.\n")
    rows = []
    for year in (1, 2, 3, 5, 9):
        found = []
        for seed in seeds:
            after, groups = {r["bot"]: r for r in bots[seed, year + 1]}, {}
            before = {r["bot"]: r for r in bots.get((seed, year - 1), [])}
            for r in bots[seed, year]:
                old, new = before.get(r["bot"]), after[r["bot"]]
                if new["profession"] == r["profession"] and (year == 1 or old["profession"] == r["profession"]):
                    groups.setdefault((r["profession"], round((old or {"skill": 0})["skill"] * 5)), []).append((r["lessons"], new["income"] - r["income"]))
            top = bottom = 0
            for pairs in groups.values():
                x, y = mean([p[0] for p in pairs]), mean([p[1] for p in pairs])
                top += sum((a - x) * (b - y) for a, b in pairs)
                bottom += sum((a - x) ** 2 for a, _ in pairs)
            price = mean([r["lessons_price"] for r in monthly["base"][seed] if (year - 1) * YEAR < r["day"] <= year * YEAR])
            found.append(top / bottom * YEAR / price if bottom else 0)
        rows.append([str(year), level(found, 2)])
    table(["Год урока", "Прибавка дохода за год к цене"], rows)


def command_trade(args, config):
    """Сёла, земля и торговцы: цена расстояний, что возят, кто торгует и богатеют ли сёла."""
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes() + str(config["seed"]).encode()).hexdigest()
    if (out / "stamp.txt").exists() and (out / "stamp.txt").read_text() != stamp:
        sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
    (out / "stamp.txt").write_text(stamp)
    worlds = TRADE_WORLDS | TRADE_NUMBERS
    for name, (_, changes) in worlds.items():
        path = out / f"{name}.toml"
        path.write_text(to_toml(changed(config, changes)))
        files = [part for kind in ("quality", "trade") for part in (f"--{kind}-csv", out / f"{name}-{kind}.csv")]
        jobs = {f"{name}.csv": ["--years", "30" if name in TRADE_WORLDS else "10", "--seeds", str(SEEDS), "--csv", out / f"{name}.csv", *files]}
        if name == "base":
            jobs = {"base.txt": ["--check"], "base-bots.csv": ["--seeds", str(SEEDS), "--bots-csv", out / "base-bots.csv"], **jobs}
        for result, options in jobs.items():
            if not (out / result).exists():
                done = subprocess.run([args.binary, "--config", path, *options], capture_output=True, text=True)
                if done.returncode and result != "base.txt":
                    sys.exit(f"{name}: {done.stderr or done.stdout}")
                if result == "base.txt":
                    (out / result).write_text(done.stdout + done.stderr)
                print(f"{result}: готово", file=sys.stderr, flush=True)
    title = lambda name: worlds[name][0]
    goods = (*GOODS, "shows", "phones", "housing", "furniture", "medicine", "lessons")
    words = dict(zip(goods, ("Еда", "Одежда", "Инструменты", "Билеты", "Телефоны", "Дом", "Мебель", "Врачи", "Учителя")))
    carried = ("food", "clothes", "tools", "phones", "furniture")
    annual, monthly = {}, {}
    for name in worlds:
        found = annual[name] = {}
        for kind in ("quality", "trade"):
            for row in read(out / f"{name}-{kind}.csv"):
                found.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]
        monthly[name] = by_seed(read(out / f"{name}.csv"))
    seeds = list(monthly["base"])

    def once(name, year, key):
        """Годовой показатель каждого мира. Нет записи – в этом году такого не было."""
        return [annual[name].get((year, key), {}).get(seed) or 0 for seed in seeds]

    def known(name, year, key):
        """То же, но только миры, где показатель есть."""
        return list(annual[name].get((year, key), {}).values())

    def yearly(name, year, key):
        """Среднее по месяцам года."""
        return [mean([r[key] or 0 for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR]) for rows in monthly[name].values()]

    def level(values, digits, scale=1):
        center, half, _ = interval([value * scale for value in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})"

    def average(name, year, key, digits, scale=1):
        values = known(name, year, key)
        return f"{mean(values) * scale:.{digits}f}" if values else "–"

    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.\n\n## Критерии (10 лет)\n")
    text = (out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))
    prices = {good: mean(yearly("trade.no_traders", 5, f"{good}_price")) for good in goods}
    sold = lambda n, y: [sum(values) / COIN for values in zip(*([price * x for x in yearly(n, y, f"{good}_sales")] for good, price in prices.items()))]
    metrics = {
        "Торговцев": (lambda n, y: yearly(n, y, "trade_workers"), 1, 1),
        "Разброс цен между сёлами": (lambda n, y: once(n, y, "spread"), 3, 1),
        "Разброс цен одежды": (lambda n, y: once(n, y, "spread_clothes"), 3, 1),
        "Разброс цен инструментов": (lambda n, y: once(n, y, "spread_tools"), 3, 1),
        "Перепродажа, % покупок": (lambda n, y: once(n, y, "resold"), 2, 100),
        "Продано за месяц, тыс. монет в ценах 5-го года": (sold, 1, 0.001),
        "Тратят за день, % денег": (lambda n, y: yearly(n, y, "turnover"), 3, 100),
        "У богатых 10%, % денег": (lambda n, y: yearly(n, y, "top10_money_share"), 1, 100),
        "Джини": (lambda n, y: yearly(n, y, "money_gini"), 3, 1),
        "Голодных, %": (lambda n, y: yearly(n, y, "hungry_share"), 2, 100),
        "Уровень жизни": (lambda n, y: once(n, y, "level"), 2, 1),
        "Средний опыт": (lambda n, y: once(n, y, "skill"), 3, 1),
        "С телефоном у беднейших 20%, %": (lambda n, y: once(n, y, "phone_owners_fifth1"), 1, 100),
        "Артистов": (lambda n, y: yearly(n, y, "shows_workers"), 1, 1),
        "Билетов в месяц": (lambda n, y: yearly(n, y, "shows_sales"), 0, 1),
        "Самый большой зал, мест": (lambda n, y: yearly(n, y, "largest_hall"), 0, 1),
        "Фермеров": (lambda n, y: yearly(n, y, "food_workers"), 0, 1),
        "Фермеров на 80% еды": (lambda n, y: yearly(n, y, "food_main_makers"), 1, 1),
        "Портных на 80% одежды": (lambda n, y: yearly(n, y, "clothes_main_makers"), 1, 1),
        "Времени в дороге, % рабочего": (lambda n, y: once(n, y, "lost_days"), 2, 100),
        "Цена еды, монет": (lambda n, y: yearly(n, y, "food_price"), 4, 1 / COIN),
        "Цена одежды, монет": (lambda n, y: yearly(n, y, "clothes_price"), 3, 1 / COIN),
    }
    for names, years in ((list(TRADE_WORLDS)[1:], (10, 30)), (list(TRADE_NUMBERS), (10,))):
        for year in years:
            print(f"\n## {year}-й год: значение и разница с миром «{title('base')}»\n")
            rows = []
            for word, (value, d, s) in metrics.items():
                old = value("base", year)
                rows.append([word, level(old, d, s), *(f"{mean(value(n, year)) * s:.{d}f}: {show_gap(value(n, year), old, d, s)}" for n in names)])
            table(["", title("base"), *map(title, names)], rows)

    print("\n## Что даёт каждое правило торговцев: разница с миром без торговцев\n")
    gains = ("Разброс цен между сёлами", "Разброс цен одежды", "Разброс цен инструментов", "Продано за месяц, тыс. монет в ценах 5-го года", "Голодных, %")
    rows = []
    for year in (10, 30):
        for name in ("base", "trade.no_discount", "trade.no_fame", "trade.first_traders"):
            pay = [a / b for a, b in zip(*(annual[name].get((year, key), {}).values() for key in ("trader_income", "other_income")))] if len(known(name, year, "trader_income")) == len(seeds) else []
            cells = [show_gap(value(name, year), value("trade.no_traders", year), d, s) for value, d, s in map(metrics.get, gains)]
            rows.append([str(year), title(name), average(name, year, "mean_traders", 1), f"{mean(pay):.2f}" if pay else "–", average(name, year, "trips", 0), average(name, year, "trip_days", 1), average(name, year, "lost_trips", 0, 100), average(name, year, "resold", 2, 100), *cells])
    table(["Год", "Мир", "Торговцев", "Доход к остальным", "Рейсов за год", "Дней в рейсе", "Убыточных, %", "Перепродажа, %", *gains], rows)

    print("\n## Вклад торговцев по годам: полный мир минус тот же без торговцев\n")
    shown = ("Разброс цен между сёлами", "Разброс цен одежды", "Продано за месяц, тыс. монет в ценах 5-го года", "Тратят за день, % денег", "Голодных, %")
    rows = []
    for year in (3, 5, 10, 15, 20, 25, 30):
        pairs = [(metrics[word], word) for word in shown]
        rows.append([str(year), *(show_gap(value("base", year), value("trade.no_traders", year), d, s) for (value, d, s), _ in pairs)])
    table(["Год", *shown], rows)
    print("\nТо же на 10-й год, когда земля отличается сильнее, 0,5–1,5.\n")
    table(list(shown), [[show_gap(value("trade.land_wide", 10), value("trade.land_wide_alone", 10), d, s) for value, d, s in map(metrics.get, shown)]])

    years = (1, 2, 3, 5, 10, 15, 20, 25, 30)
    print("\n## Тридцать лет, всё включено\n")
    late = {"Тратят за день, %": ("turnover", 3, 100), "У богатых 10%, %": ("top10_money_share", 1, 100), "Джини": ("money_gini", 3, 1), "Голодных, %": ("hungry_share", 2, 100)}
    table(["Год", *(f"{word}, {who}" for word in late for who in ("сейчас", "2д.2"))], [[str(y), *(f"{mean(yearly(n, y, key)) * s:.{d}f}" for key, d, s in late.values() for n in ("base", "trade.stage_2d2"))] for y in years])
    print("\nСредние цены, монет.\n")
    table(["Год", *words.values()], [[str(y), *(f"{mean(yearly('base', y, f'{g}_price')) / COIN:.3g}" for g in goods)] for y in years])
    print("\nСколько ботов в каждой профессии.\n")
    table(["Год", *words.values(), "Торговля"], [[str(y), *(f"{mean(yearly('base', y, f'{g}_workers')):.0f}" for g in (*goods, "trade"))] for y in years])

    print("\n## Почему деньги лежат\n\nПервые три строки – доли денег пятой части за день, %. Остальные – что остановило владельцев этих денег, вместе 100%.\n")
    stops = {
        "можно потратить": "limit", "потрачено": "spent", "на инструменты": "tools", "дневной предел выбран": "budget", "копит на крупное": "saving", "не встретил подходящего": "not_met",
        "дороже ценности": "too_dear", "личный потолок": "ceiling", "бережливость": "frugality", "нечего купить": "empty_market",
    }
    for y in (10, 20, 30):
        print(f"\n{y}-й год.")
        table(["Что с деньгами", *(f"{i}-я пятая" for i in range(1, 6))], [[word, *(average("base", y, f"idle_{key}_fifth{i}", 1, 100) for i in range(1, 6))] for word, key in stops.items()])
    print("\n## Рейсы\n")
    kinds = {
        "Торговцев": ("mean_traders", 1, 1), "Без дела, % дней": ("idle_traders", 0, 100), "Рейсов за год": ("trips", 0, 1), "Дней в рейсе": ("trip_days", 1, 1),
        "Расстояние, клеток": ("trip_distance", 1, 1), "Убыточных, %": ("lost_trips", 0, 100), "Брошенных, %": ("abandoned", 0, 100), "Выручка к закупке": ("markup", 2, 1),
        "Перепродажа, % покупок": ("resold", 2, 100), "Голодают, % дней": ("hungry_traders", 1, 100), "Торговцы среди голодных, %": ("hungry_who_trade", 0, 100),
    }
    rows = []
    for y in years:
        pay = [a / b for a, b in zip(*(known("base", y, key) for key in ("trader_income", "other_income")))] if len(known("base", y, "trader_income")) == len(seeds) else []
        rows.append([str(y), *(average("base", y, key, d, s) for key, d, s in kinds.values()), f"{mean(pay):.2f}" if pay else "–"])
    table(["Год", *kinds, "Доход торговца к остальным"], rows)
    print("\nЧто возят: доля рейсов, %.\n")
    table(["Год", *(words[g] for g in carried)], [[str(y), *(average("base", y, f"trips_{g}", 1, 100) for g in carried)] for y in years])
    print("\nРазброс цен между сёлами: с торговцами / без них.\n")
    table(["Год", *(words[g] for g in carried)], [[str(y), *(f"{average('base', y, f'spread_{g}', 3)} / {average('trade.no_traders', y, f'spread_{g}', 3)}" for g in carried)] for y in years])

    print("\n## Кто что делает: сёла и земля\n\nСвязь выпуска села с его землёй – от -1 до 1. Неровность – разброс выпуска сёл к среднему.\n")
    parts = {"Завезли торговцы, %": ("carried", 2, 100), "Съездили сами, %": ("fetched", 2, 100), "Связь с землёй": ("land", 2, 1), "Неровность": ("uneven", 2, 1)}
    for y in (3, 10, 30):
        print(f"\n{y}-й год.")
        table(["Товар", *parts], [[words[g], *(average("base", y, f"{key}_{g}", d, s) for key, d, s in parts.values())] for g in carried])

    print("\n## Богатеют ли сёла\n\nДеньги на жителя. Связь – по 16 сёлам каждого мира, от -1 до 1.\n")
    count = config["villages"]["per_side"] ** 2
    village = lambda y, key, seed: [annual["base"][y, f"village_{key}_{i}"][seed] for i in range(count)]
    link = lambda a, b: statistics.correlation(a, b)
    rows = []
    for y in years:
        money = [village(y, "money", seed) for seed in seeds]
        ends = [max(m) / min(m) for m in money]
        rows.append([
            str(y), average("base", y, "village_gap", 2), average("trade.no_traders", y, "village_gap", 2), average("trade.no_land", y, "village_gap", 2), f"{statistics.median(ends):.1f}",
            level([link(m, village(1, "money", seed)) for m, seed in zip(money, seeds)], 2) if y > 1 else "–",
            level([link(m, village(y, "land", seed)) for m, seed in zip(money, seeds)], 2),
        ])
    table(["Год", "Разброс к среднему", "без торговцев", "без земли", "Богатейшее к беднейшему, медиана", "Связь с деньгами 1-го года", "Связь со средней землёй"], rows)
    late_pairs = [(link(village(10, "money", seed), village(20, "money", seed)), link(village(20, "money", seed), village(30, "money", seed))) for seed in seeds]
    print(f"\nСвязь денег сёл 10-го и 20-го года: {level([a for a, _ in late_pairs], 2)}, 20-го и 30-го: {level([b for _, b in late_pairs], 2)}.")

    bots = {}
    for row in read(out / "base-bots.csv"):
        bots.setdefault((row["seed"], int(row["year"])), []).append(row)
    print("\n## Кто становится торговцем\n\nСредние по всем мирам. Деньги – место по богатству в своём мире год назад, от 0 до 1. Черты – от 0 до 1.\n")
    traits = ("resolve", "ambition", "envy", "frugality")
    rows = []
    for y in (2, 3, 5, 10):
        fresh, rest = [], []
        for seed in seeds:
            before = sorted(bots[seed, y - 1], key=lambda r: r["money"])
            rank = {r["bot"]: i / (len(before) - 1) for i, r in enumerate(before)}
            old = {r["bot"]: r for r in before}
            for r in bots[seed, y]:
                past = old[r["bot"]]
                if past["profession"] != "trade":
                    (fresh if r["profession"] == "trade" else rest).append([rank[r["bot"]], r["talent"], past["career_changes"], *(r[t] for t in traits)])
        for who, group in (("новые торговцы", fresh), ("остальные", rest)):
            rows.append([str(y), who, str(len(group)), *(f"{mean(column):.2f}" for column in zip(*group))] if group else [str(y), who, "0"])
    table(["Год", "Кто", "Ботов", "Деньги", "Талант", "Менял дело раньше, раз", "Решимость", "Амбициозность", "Завистливость", "Бережливость"], rows)

    print("\nЧто с ними через 10 лет: деньги к среднему в мире.\n")
    traded, rich = {}, []
    for seed in seeds:
        for y in range(1, 11):
            for r in bots[seed, y]:
                if r["profession"] == "trade":
                    traded[seed, r["bot"]] = traded.get((seed, r["bot"]), 0) + 1
    groups = {"ни разу не застали торговцем": lambda n, now: n == 0, "торговал 1 год": lambda n, now: n == 1, "2–3 года": lambda n, now: 2 <= n <= 3, "4 года и дольше": lambda n, now: n >= 4, "торгует сейчас": lambda n, now: now}
    for who, belongs in groups.items():
        found = []
        for seed in seeds:
            world = bots[seed, 10]
            average_money = mean([r["money"] for r in world])
            found += [r["money"] / average_money for r in world if belongs(traded.get((seed, r["bot"]), 0), r["profession"] == "trade")]
        rich.append([who, str(len(found)), f"{mean(found):.2f}", f"{statistics.median(found):.2f}"] if found else [who, "0", "–", "–"])
    table(["Кто", "Ботов", "В среднем", "Медиана"], rich)


def command_firms(args, config):
    """Фирмы: кто нанимает и нанимается, что с зарплатами и закрытиями и лучше ли от этого миру и бедным."""
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes() + str(config["seed"]).encode()).hexdigest()
    if (out / "stamp.txt").exists() and (out / "stamp.txt").read_text() != stamp:
        sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
    (out / "stamp.txt").write_text(stamp)
    worlds = FIRM_WORLDS | FIRM_NUMBERS
    kinds = ("quality", "trade", "firms")
    for name, (_, changes) in worlds.items():
        path = out / f"{name}.toml"
        path.write_text(to_toml(changed(config, changes)))
        files = [part for kind in kinds for part in (f"--{kind}-csv", out / f"{name}-{kind}.csv")]
        jobs = {f"{name}.csv": ["--years", "30" if name in FIRM_WORLDS else "10", "--seeds", str(SEEDS), "--csv", out / f"{name}.csv", *files]}
        if name in ("base", NO_FIRMS):
            jobs[f"{name}-bots.csv"] = ["--seeds", str(SEEDS), "--bots-csv", out / f"{name}-bots.csv"]
        if name == "base":
            jobs = {"base.txt": ["--check"], **jobs}
        for result, options in jobs.items():
            if not (out / result).exists():
                done = subprocess.run([args.binary, "--config", path, *options], capture_output=True, text=True)
                if done.returncode and result != "base.txt":
                    sys.exit(f"{name}: {done.stderr or done.stdout}")
                if result == "base.txt":
                    (out / result).write_text(done.stdout + done.stderr)
                print(f"{result}: готово", file=sys.stderr, flush=True)
    title = lambda name: worlds[name][0]
    goods = (*GOODS, "shows", "phones", "housing", "furniture", "medicine", "lessons")
    words = dict(zip(goods, ("Еда", "Одежда", "Инструменты", "Билеты", "Телефоны", "Дом", "Мебель", "Врачи", "Учителя")))
    annual, monthly = {}, {}
    for name in worlds:
        found = annual[name] = {}
        for kind in kinds:
            for row in read(out / f"{name}-{kind}.csv"):
                found.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]
        monthly[name] = by_seed(read(out / f"{name}.csv"))
    seeds = list(monthly["base"])

    def once(name, year, key):
        """Годовой показатель каждого мира. Нет записи – в этом году такого не было."""
        return [annual[name].get((year, key), {}).get(seed) or 0 for seed in seeds]

    def average(name, year, key, digits, scale=1):
        """Среднее по мирам, где показатель есть."""
        values = list(annual[name].get((year, key), {}).values())
        return f"{mean(values) * scale:.{digits}f}" if values else "–"

    def yearly(name, year, key):
        """Среднее по месяцам года."""
        return [mean([r[key] or 0 for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR]) for rows in monthly[name].values()]

    def level(values, digits, scale=1):
        center, half, _ = interval([value * scale for value in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})"

    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.\n\n## Критерии (10 лет)\n")
    text = (out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))
    prices = {good: mean(yearly(NO_FIRMS, 5, f"{good}_price")) for good in goods}
    total = lambda columns: [sum(values) / COIN for values in zip(*columns)]
    sold = lambda n, y: total([price * x for x in yearly(n, y, f"{good}_sales")] for good, price in prices.items())
    bought_by = lambda n, y, fifth: total([price * x / 12 for x in once(n, y, f"{good}_sold_fifth{fifth}")] for good, price in prices.items())
    metrics = {
        "Фирм с работниками": (lambda n, y: once(n, y, "firms"), 1, 1),
        "Из них от двух человек": (lambda n, y: once(n, y, "teams"), 1, 1),
        "Работников, в среднем за год": (lambda n, y: once(n, y, "days_hired"), 1, 1),
        "Безработных, %": (lambda n, y: once(n, y, "jobless"), 2, 100),
        "Продано за месяц, тыс. монет в ценах 5-го года": (sold, 1, 0.001),
        "Из них беднейшим 20%": (lambda n, y: bought_by(n, y, 1), 2, 0.001),
        "Голодных, %": (lambda n, y: yearly(n, y, "hungry_share"), 2, 100),
        "Голодных среди беднейших 20%, %": (lambda n, y: once(n, y, "hungry_fifth1"), 2, 100),
        "С телефоном у беднейших 20%, %": (lambda n, y: once(n, y, "phone_owners_fifth1"), 1, 100),
        "Мастеров беднее стоимости еды": (lambda n, y: yearly(n, y, "poor_masters"), 1, 1),
        "Уровень жизни": (lambda n, y: once(n, y, "level"), 2, 1),
        "Тратят за день, % денег": (lambda n, y: yearly(n, y, "turnover"), 3, 100),
        "У богатых 10%, % денег": (lambda n, y: yearly(n, y, "top10_money_share"), 1, 100),
        "Джини": (lambda n, y: yearly(n, y, "money_gini"), 3, 1),
        "Портных на 80% одежды": (lambda n, y: once(n, y, "clothes_makers"), 1, 1),
        "Мастеров на 80% телефонов": (lambda n, y: once(n, y, "phones_makers"), 1, 1),
        "Торговцев": (lambda n, y: yearly(n, y, "trade_workers"), 1, 1),
        "Цена еды, монет": (lambda n, y: yearly(n, y, "food_price"), 4, 1 / COIN),
        "Цена одежды, монет": (lambda n, y: yearly(n, y, "clothes_price"), 3, 1 / COIN),
        "Цена телефона, монет": (lambda n, y: yearly(n, y, "phones_price"), 1, 1 / COIN),
    }
    for names, years in ((list(FIRM_WORLDS)[1:], (10, 30)), (list(FIRM_NUMBERS), (10,))):
        for year in years:
            print(f"\n## {year}-й год: значение и разница с миром «{title('base')}»\n")
            rows = []
            for word, (value, d, s) in metrics.items():
                old = value("base", year)
                rows.append([word, level(old, d, s), *(f"{mean(value(n, year)) * s:.{d}f}: {show_gap(value(n, year), old, d, s)}" for n in names)])
            table(["", title("base"), *map(title, names)], rows)

    years = (1, 2, 3, 5, 10, 15, 20, 25, 30)
    print("\n## Вклад фирм по годам: полный мир минус тот же без фирм\n")
    shown = ("Продано за месяц, тыс. монет в ценах 5-го года", "Из них беднейшим 20%", "Голодных среди беднейших 20%, %", "С телефоном у беднейших 20%, %", "Джини", "Тратят за день, % денег")
    table(["Год", *shown], [[str(y), *(show_gap(value("base", y), value(NO_FIRMS, y), d, s) for value, d, s in map(metrics.get, shown))] for y in years])
    print("\n## Вклад торговцев в голод по годам: полный мир минус тот же без торговцев\n")
    shown = ("Голодных, %", "Продано за месяц, тыс. монет в ценах 5-го года")
    table(["Год", *shown], [[str(y), *(show_gap(value("base", y), value("firms.no_traders", y), d, s) for value, d, s in map(metrics.get, shown))] for y in years])

    print("\n## Фирмы по годам\n")
    sizes = {"1": "1", "2_4": "2–4", "5_9": "5–9", "10_14": "10–14", "15_20": "15–20"}
    table(
        ["Год", *(f"работников {word}" for word in sizes.values()), "в самой большой", *(f"{words[g]}: фирм / работников" for g in goods if g != "shows")],
        [[str(y), *(average("base", y, f"size_{key}", 2) for key in sizes), average("base", y, "largest", 1), *(f"{average('base', y, f'firms_{g}', 1)} / {average('base', y, f'hired_{g}', 1)}" for g in goods if g != "shows")] for y in years],
    )
    print("\nЗакрытия за год. Срок жизни и размер – у фирм, где хоть кто-то работал.\n")
    reasons = {"разорились": "bankrupt", "невыгодны владельцу": "unprofitable", "остались без людей": "deserted", "никого не наняли": "never_hired"}
    table(["Год", *reasons, "прожили дней", "работников в лучшее время", "не выплачено, % зарплат"], [[str(y), *(average("base", y, f"closed_{key}", 1) for key in reasons.values()), average("base", y, "closed_days", 0), average("base", y, "closed_workers", 2), average("base", y, "unpaid", 2, 100)] for y in years])

    print("\n## Зарплаты\n\nДеньги – монет в день. Доход мастеров – без владельцев фирм.\n")
    ratio = lambda y, above, below: f"{mean(once('base', y, above)) / max(mean(yearly('base', y, below)), 1e-9):.2f}"
    table(
        ["Год", "Зарплата", "к тому, что приносит работник", "к выручке фирм", "Доход работника", "Доход мастеров", "Доход владельцев", "Зарплата в днях еды", "Зарплата в вещах одежды"],
        [[str(y), average("base", y, "wage", 2, 1 / COIN), average("base", y, "wage_to_contribution", 2), average("base", y, "wage_share", 2), *(average("base", y, f"income_{role}", 2, 1 / COIN) for role in ("hired", "masters", "owners")), ratio(y, "wage", "food_price"), ratio(y, "wage", "clothes_price")] for y in years],
    )
    print("\nГолодных дней, %.\n")
    roles = {"мастера": "masters", "владельцы": "owners", "работники": "hired", "безработные": "jobless"}
    table(["Год", *roles], [[str(y), *(average("base", y, f"hungry_{role}", 2, 100) for role in roles.values())] for y in years])

    print("\n## Сходится ли производство к немногим\n\nСколько мастеров дают 80% продаж и какую долю, %, продаёт самый крупный: с фирмами / без них.\n")
    makers = [g for g in goods]
    pair = lambda y, key, d, s=1: f"{average('base', y, key, d, s)} / {average(NO_FIRMS, y, key, d, s)}"
    table(["Год", *(words[g] for g in makers)], [[str(y), *(f"{pair(y, f'{g}_makers', 1)}; {pair(y, f'top_seller_{g}', 1, 100)}" for g in makers)] for y in (5, 10, 20, 30)])
    print("\nКакую долю товара продают фирмы, %.\n")
    table(["Год", *(words[g] for g in goods)], [[str(y), *(average("base", y, f"sold_by_firms_{g}", 1, 100) for g in goods)] for y in years])

    print("\n## Телефоны между волнами\n\nПродажи по полугодиям с 4-го года: самое слабое полугодие к среднему и разброс полугодий к среднему.\n")
    def waves(name, first, last):
        lows, spreads = [], []
        for rows in monthly[name].values():
            halves = [sum(r["phones_sales"] or 0 for r in rows if start < r["day"] <= start + YEAR // 2) for start in range((first - 1) * YEAR, last * YEAR, YEAR // 2)]
            lows.append(min(halves) / mean(halves))
            spreads.append(statistics.pstdev(halves) / mean(halves))
        return lows, spreads
    rows = []
    for first, last in ((4, 10), (11, 20), (21, 30)):
        (low, spread), (old_low, old_spread) = waves("base", first, last), waves(NO_FIRMS, first, last)
        rows.append([f"{first}–{last}", level(low, 2), show_gap(low, old_low, 2), level(spread, 2), show_gap(spread, old_spread, 2)])
    table(["Годы", "Слабейшее полугодие", "минус без фирм", "Разброс", "минус без фирм"], rows)

    print("\n## Застой денег\n")
    stops = {"потрачено": "spent", "дневной предел выбран": "budget", "копит на крупное": "saving", "не встретил подходящего": "not_met", "дороже ценности": "too_dear", "личный потолок": "ceiling", "бережливость": "frugality", "нечего купить": "empty_market"}
    print("Что с деньгами богатейшей пятой части, %: с фирмами / без них.\n")
    table(["Год", *stops], [[str(y), *(pair(y, f"idle_{key}_fifth5", 1, 100) for key in stops.values())] for y in (10, 20, 30)])
    print("\nСредние цены, монет.\n")
    table(["Год", *words.values()], [[str(y), *(f"{mean(yearly('base', y, f'{g}_price')) / COIN:.3g}" for g in goods)] for y in years])
    print("\nСколько ботов в каждой профессии, вместе с работниками.\n")
    table(["Год", *words.values(), "Торговля"], [[str(y), *(f"{mean(yearly('base', y, f'{g}_workers')):.0f}" for g in (*goods, "trade"))] for y in years])

    bots = {name: {(row["seed"], int(row["year"]), row["bot"]): row for row in read(out / f"{name}-bots.csv")} for name in ("base", NO_FIRMS)}
    numbers = range(config["population"])
    traits = {"Амбициозность": "ambition", "Решимость": "resolve", "Риск": "risk", "Бережливость": "frugality", "Талант": "talent", "Опыт": "skill"}
    print("\n## Кто нанимает и кто нанимается\n\nВ конце года. Деньги – место по богатству в своём мире год назад, от 0 до 1.\n")
    def role(row):
        return "безработные" if row["jobless"] else "работники" if row["employer"] is not None else "владельцы" if row["firm_workers"] else "мастера"
    rows = []
    for y in (3, 5, 10):
        groups = {}
        for seed in seeds:
            order = sorted(numbers, key=lambda b: bots["base"][seed, y - 1, b]["money"] + bots["base"][seed, y - 1, b]["firm_money"])
            rank = {b: i / (len(order) - 1) for i, b in enumerate(order)}
            for b in numbers:
                row = bots["base"][seed, y, b]
                groups.setdefault(role(row), []).append([rank[b], row["career_changes"], *(row[key] for key in traits.values())])
        rows += [[str(y), who, str(len(groups[who])), *(f"{mean(column):.2f}" for column in zip(*groups[who]))] for who in ("мастера", "владельцы", "работники", "безработные") if who in groups]
    table(["Год", "Кто", "Ботов", "Деньги", "Менял дело, раз", *traits], rows)

    print("\n## Лучше ли работнику, чем ему же в мире без фирм\n\nТот же бот, тот же год. Доход, траты и деньги – к среднему по своему миру, поэтому 1 – как у всех. Разница – по мирам.\n")
    rows = []
    ways = {"работали на других от 90 дней": lambda r: r["hired_days"] >= 90, "владели фирмой в конце года": lambda r: r["firm_workers"] > 0, "искали работу от 30 дней": lambda r: r["jobless_days"] >= 30}
    for y in (3, 5, 10):
        for who, belongs in ways.items():
            gaps, count = {key: ([], []) for key in ("income", "spent", "wealth", "level", "hungry_days")}, 0
            for seed in seeds:
                chosen = [b for b in numbers if belongs(bots["base"][seed, y, b])]
                count += len(chosen)
                if not chosen:
                    continue
                for key, (with_firms, without) in gaps.items():
                    for name, values in (("base", with_firms), (NO_FIRMS, without)):
                        value = lambda b: (row := bots[name][seed, y, b])["money"] + row["firm_money"] if key == "wealth" else bots[name][seed, y, b][key]
                        usual = 1 if key in ("level", "hungry_days") else mean([value(b) for b in numbers])
                        values.append(mean([value(b) for b in chosen]) / usual)
            cells = [f"{mean(new):.2f}: {show_gap(new, old, 2)}" if len(new) == len(seeds) else f"{mean(new):.2f} и {mean(old):.2f}, миров {len(new)}" if new else "–" for new, old in gaps.values()]
            rows.append([str(y), who, str(count), *cells])
    table(["Год", "Кто", "Ботов", "Доход", "Траты на себя", "Деньги", "Уровень жизни", "Голодных дней"], rows)


def command_hiring(args, config):
    """Вклад двух правил этапа 3а.1: надолго ли нанимают, кому стало лучше и почему пропадают фирмы."""
    out = args.out
    out.mkdir(parents=True, exist_ok=True)
    stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes() + str(config["seed"]).encode()).hexdigest()
    if (out / "stamp.txt").exists() and (out / "stamp.txt").read_text() != stamp:
        sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
    (out / "stamp.txt").write_text(stamp)
    kinds = ("quality", "firms", "hires")
    for name, (_, changes) in HIRING_WORLDS.items():
        path = out / f"{name}.toml"
        path.write_text(to_toml(changed(config, changes)))
        files = [part for kind in kinds for part in (f"--{kind}-csv", out / f"{name}-{kind}.csv")]
        jobs = {f"{name}.csv": ["--years", "30", "--seeds", str(SEEDS), "--csv", out / f"{name}.csv", *files]}
        if name == "base":
            jobs = {"base.txt": ["--check"], **jobs}
        for result, options in jobs.items():
            if not (out / result).exists():
                done = subprocess.run([args.binary, "--config", path, *options], capture_output=True, text=True)
                if done.returncode and result != "base.txt":
                    sys.exit(f"{name}: {done.stderr or done.stdout}")
                if result == "base.txt":
                    (out / result).write_text(done.stdout + done.stderr)
                print(f"{result}: готово", file=sys.stderr, flush=True)
    goods = (*GOODS, "shows", "phones", "housing", "furniture", "medicine", "lessons")
    words = dict(zip(goods, ("Еда", "Одежда", "Инструменты", "Билеты", "Телефоны", "Дом", "Мебель", "Врачи", "Учителя")))
    title = lambda name: HIRING_WORLDS[name][0]
    annual, monthly, hires = {}, {}, {}
    for name in HIRING_WORLDS:
        found = annual[name] = {}
        for kind in ("quality", "firms"):
            for row in read(out / f"{name}-{kind}.csv"):
                found.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]
        monthly[name] = by_seed(read(out / f"{name}.csv"))
        hires[name] = read(out / f"{name}-hires.csv")
    seeds = list(monthly["base"])
    end = max(row["day"] for row in next(iter(monthly["base"].values())))

    def around(values):
        """Среднее и половина 95% интервала. Миров бывает меньше 20: не во всех нанимали."""
        freedom = len(values) - 1
        quantile = next(t for limit, t in T95_SMALL if freedom >= limit)
        return mean(values), quantile * statistics.stdev(values) / math.sqrt(len(values))

    def diff(new, old, digits, scale=1):
        center, half = around([(a - b) * scale for a, b in zip(new, old, strict=True)])
        mark = "**" if abs(center) > half else ""
        return f"{mark}{center:+.{digits}f}{mark} ({center - half:.{digits}f}…{center + half:.{digits}f})".replace("-", "−")

    def once(name, year, key):
        return [annual[name].get((year, key), {}).get(seed) or 0 for seed in seeds]

    def over(name, years, key):
        """Среднее за год по нескольким годам в каждом мире."""
        return [mean(values) for values in zip(*(once(name, year, key) for year in years))]

    def yearly(name, year, key):
        return [mean([r[key] or 0 for r in rows if (year - 1) * YEAR < r["day"] <= year * YEAR]) for rows in monthly[name].values()]

    def level(values, digits, scale=1):
        if len(values) < 2:
            return "–"
        center, half = around([value * scale for value in values])
        return f"{center:.{digits}f} ({center - half:.{digits}f}…{center + half:.{digits}f})".replace("-", "−")

    def average(name, year, key, digits, scale=1):
        values = list(annual[name].get((year, key), {}).values())
        return f"{mean(values) * scale:.{digits}f}" if values else "–"

    def kept(name, first, last, good=None):
        """Доля оставшихся через полгода по мирам. Мир, где в эти годы не нанимали, пропускаем: `None`."""
        found = {seed: [] for seed in seeds}
        for row in hires[name]:
            if first <= (row["day"] - 1) // YEAR + 1 <= last and row["day"] + 180 <= end and good in (None, row["good"]):
                found[row["seed"]].append(row["days"] is None or row["days"] >= 180)
        return [mean(values) if values else None for values in found.values()]

    def lifetime(name, years):
        """Сколько прожили закрывшиеся за эти годы фирмы."""
        found = []
        for i in range(len(seeds)):
            counts = [sum(once(name, y, f"closed_{key}")[i] for key in ("bankrupt", "unprofitable", "deserted")) for y in years]
            days = [once(name, y, "closed_days")[i] for y in years]
            found.append(sum(c * d for c, d in zip(counts, days)) / sum(counts) if sum(counts) else None)
        return found

    prices = {good: mean(yearly("hiring.no_firms", 5, f"{good}_price")) for good in goods}
    total = lambda columns: [sum(values) / COIN for values in zip(*columns)]
    sold = lambda n, y: total([price * x for x in yearly(n, y, f"{good}_sales")] for good, price in prices.items())
    by_poor = lambda n, y: total([price * x / 12 for x in once(n, y, f"{good}_sold_fifth1")] for good, price in prices.items())
    decade = lambda y: range(max(2, y - 9), y + 1)
    metrics = {
        "Фирм с работниками": (lambda n, y: once(n, y, "firms"), 1, 1),
        "Из них от двух человек": (lambda n, y: once(n, y, "teams"), 1, 1),
        "В самой большой работников": (lambda n, y: once(n, y, "largest"), 1, 1),
        "Работников, в среднем за год": (lambda n, y: once(n, y, "days_hired"), 1, 1),
        "Безработных, %": (lambda n, y: once(n, y, "jobless"), 2, 100),
        "Осталось через полгода, % нанятых за 8 лет до этого": (lambda n, y: kept(n, y - 8, y - 1), 1, 100),
        "Прожили закрывшиеся за 9–10 лет фирмы, дней": (lambda n, y: lifetime(n, decade(y)), 0, 1),
        "Продано за месяц, тыс. монет в ценах 5-го года": (sold, 1, 0.001),
        "Из них беднейшим 20%": (by_poor, 2, 0.001),
        "Голодных, %": (lambda n, y: yearly(n, y, "hungry_share"), 2, 100),
        "Голодных среди беднейших 20%, %": (lambda n, y: once(n, y, "hungry_fifth1"), 2, 100),
        "Джини": (lambda n, y: yearly(n, y, "money_gini"), 3, 1),
        "У богатых 10%, % денег": (lambda n, y: yearly(n, y, "top10_money_share"), 1, 100),
        "Доход одиночек, монет в день": (lambda n, y: once(n, y, "income_masters"), 3, 1 / COIN),
        "Доход работников, монет в день": (lambda n, y: [annual[n].get((y, "income_hired"), {}).get(s) for s in seeds], 3, 1 / COIN),
        "Голодных одиночек, %": (lambda n, y: once(n, y, "hungry_masters"), 2, 100),
        "Мастеров беднее стоимости еды": (lambda n, y: yearly(n, y, "poor_masters"), 1, 1),
    }

    def gap(new, old, digits, scale):
        """Пары, где показатель есть в обоих мирах."""
        pairs = [(a, b) for a, b in zip(new, old) if a is not None and b is not None]
        note = "" if len(pairs) == len(new) else f", миров {len(pairs)}"
        return diff([a for a, _ in pairs], [b for _, b in pairs], digits, scale) + note if len(pairs) > 1 else "–"

    known = lambda values: [value for value in values if value is not None]
    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.\n\n## Критерии (10 лет)\n")
    text = (out / "base.txt").read_text()
    print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))
    pairs = (("hiring.steady", "hiring.old"), ("hiring.reach", "hiring.old"), ("base", "hiring.old"), ("base", "hiring.steady"), ("base", "hiring.reach"), ("base", "hiring.no_firms"))
    for year in (10, 30):
        print(f"\n## {year}-й год: четыре мира и вклад правил\n")
        rows = []
        for word, (value, d, s) in metrics.items():
            levels = [level(known(value(n, year)), d, s) for n in ("hiring.old", "hiring.steady", "hiring.reach", "base")]
            has_solo = not word.startswith(("Фирм", "Из них от", "В самой", "Работников", "Безраб", "Осталось", "Прожили", "Доход работ", "Мастеров"))
            gaps = [gap(value(a, year), value(b, year), d, s) if b != "hiring.no_firms" or has_solo else "–" for a, b in pairs]
            rows.append([word, *levels, *gaps])
        table(["", *map(title, ("hiring.old", "hiring.steady", "hiring.reach", "base")), *(f"{title(a)} − {title(b)}" for a, b in pairs)], rows)

    four = ("hiring.old", "hiring.steady", "hiring.reach", "base")
    years = (1, 2, 3, 5, 10, 15, 20, 25, 30)
    print("\n## Надолго ли нанимают\n\nДоля оставшихся через полгода, %, в среднем по мирам, и число наймов во всех мирах.\n")
    spans = ((2, 9), (10, 19), (20, 29))
    count = lambda n, first, last, good=None: sum(first <= (r["day"] - 1) // YEAR + 1 <= last and good in (None, r["good"]) for r in hires[n])
    cell = lambda n, a, b, good=None: f"{level(known(kept(n, a, b, good)), 0, 100)}; {count(n, a, b, good)}"
    rows = [[f"{a}–{b}", "все", *(cell(n, a, b) for n in four)] for a, b in spans]
    rows += [[f"{a}–{b}", words[g], *(cell(n, a, b, g) for n in four)] for a, b in spans for g in goods if any(count(n, a, b, g) for n in four)]
    table(["Годы", "Товар", *map(title, four)], rows)
    print("\nПочему ушли раньше полугода, % всех наймов за годы 2–9 и 20–29.\n")
    reasons = {"товар залежался": "stale", "не окупались": "loss", "фирма закрылась": "closed", "в своё дело": "own_business", "в другую фирму": "other_firm"}
    def left(n, first, last):
        ours = [r for r in hires[n] if first <= (r["day"] - 1) // YEAR + 1 <= last]
        return [f"{100 * mean([r['reason'] == key and r['days'] < 180 for r in ours]):.0f}" if ours else "–" for key in reasons.values()]
    table(["Мир", "Годы", *reasons], [[title(n), f"{a}–{b}", *left(n, a, b)] for n in four for a, b in ((2, 9), (20, 29))])
    print("\n## Продажи до и после первого найма\n\nВ день, в среднем за месяц, годы 1–9. Только мастера, которые полгода до и полгода после занимались этим делом.\n")
    months = [f"sold_before_m{m}" for m in (6, 3, 2, 1)] + [f"sold_after_m{m}" for m in (1, 2, 3, 6)] + ["made_before_m1", "made_after_m3", "made_after_m6"]
    rows = []
    for n in four:
        for g in goods:
            whole = [r for r in hires[n] if r["is_first"] and r["good"] == g and r["day"] <= 9 * YEAR and r["sold_before_m6"] is not None and r["sold_after_m6"] is not None]
            if len(whole) >= 10:
                rows.append([title(n), words[g], str(len(whole)), *(f"{mean([r[m] for r in whole]):.2f}" for m in months)])
    table(["Мир", "Товар", "Наймов", "за 6-й месяц до", "3-й", "2-й", "последний", "1-й после", "2-й", "3-й", "6-й", "выпуск до", "через 3 месяца", "через 6"], rows)

    print("\n## Фирмы по годам: фирм / работников\n")
    shown = [g for g in goods if g != "shows"]
    table(["Мир", "Год", "всего", *(words[g] for g in shown)], [[title(n), str(y), f"{average(n, y, 'firms', 1)} / {average(n, y, 'hired', 1)}", *(f"{average(n, y, f'firms_{g}', 1)} / {average(n, y, f'hired_{g}', 1)}" for g in shown)] for n in four for y in years])
    print("\nРазмеры в 10-м и 30-м году, фирм.\n")
    sizes = {"1": "1", "2_4": "2–4", "5_9": "5–9", "10_14": "10–14", "15_20": "15–20"}
    table(["Мир", "Год", *sizes.values()], [[title(n), str(y), *(average(n, y, f"size_{key}", 2) for key in sizes)] for n in four for y in (10, 30)])
    print("\nЗакрытия за год.\n")
    closed = {"разорились": "bankrupt", "невыгодны владельцу": "unprofitable", "остались без людей": "deserted", "никого не наняли": "never_hired"}
    table(["Мир", "Годы", *closed], [[title(n), f"{a}–{b}", *(f"{mean(over(n, range(a, b + 1), f'closed_{key}')):.2f}" for key in closed.values())] for n in four for a, b in ((1, 10), (11, 20), (21, 30))])

    print("\n## Сколько продают 10 крупнейших продавцов, %\n\nВ скобках – сколько мастеров дают 80%.\n")
    top = lambda n, y, g: f"{average(n, y, f'top10_sellers_{g}', 1, 100)} ({average(n, y, f'{g}_makers', 0)})"
    table(["Мир", "Год", *words.values()], [[title(n), str(y), *(top(n, y, g) for g in goods)] for n in (*four, "hiring.no_firms") for y in (10, 20, 30)])
    print("\nОба правила минус 3а и минус без фирм, п. п.\n")
    table(["Год", "Минус", *(words[g] for g in goods)], [[str(y), title(n), *(diff(once("base", y, f"top10_sellers_{g}"), once(n, y, f"top10_sellers_{g}"), 1, 100) for g in goods)] for y in (10, 30) for n in ("hiring.old", "hiring.no_firms")])

    print("\n## Встречи, где покупатель обошёл всех, %\n\nВсе встречи / встречи с фирмами, мир с обоими правилами.\n")
    table(["Год", *words.values()], [[str(y), *(f"{average('base', y, f'unavoidable_{g}', 0, 100)} / {average('base', y, f'unavoidable_firms_{g}', 0, 100)}" for g in goods)] for y in years])
    print("\nКакая доля встреч и продаж приходится на фирмы, %.\n")
    table(["Мир", "Год", *words.values()], [[title(n), str(y), *(f"{average(n, y, f'met_firms_{g}', 1, 100)} / {average(n, y, f'sold_by_firms_{g}', 1, 100)}" for g in goods)] for n in ("hiring.steady", "base") for y in (10, 20, 30)])

    print("\n## Почему пропадают фирмы\n\nМастера без фирмы, в среднем за месяц: что мешает нанять.\n")
    barriers = {"не разбирают": "no_demand", "разбирают недавно": "short_demand", "не окупится": "does_not_pay", "мало денег": "no_money", "ничего": "ready"}
    for n in ("base", "hiring.old"):
        print(f"\n{title(n)}\n")
        table(["Товар", "Год", *barriers, "наймов в год", "работников"], [[words[g], str(y), *(f"{mean(once(n, y, f'barrier_{key}_{g}')):.1f}" for key in barriers.values()), f"{count(n, y, y, g) / len(seeds):.1f}", average(n, y, f"hired_{g}", 1)] for g in ("clothes", "tools", "housing") for y in (2, 5, 8, 10, 12, 15, 18, 20, 22, 25, 28, 30)])

    print("\n## Польза торговцев (критерий 27) с фирмами и без них\n\nПродано с торговцами минус без них, % к миру без них, в ценах 5-го года.\n")
    def traders(with_them, without, y):
        return [100 * (a / b - 1) for a, b in zip(sold(with_them, y), sold(without, y))]
    trios = {"оба правила": ("base", "hiring.idle"), "3а": ("hiring.old", "hiring.old_idle"), "без фирм": ("hiring.no_firms", "hiring.no_firms_idle")}
    rows = []
    for y in years:
        gains = {word: traders(*names, y) for word, names in trios.items()}
        rows.append([str(y), *(level(gain, 1) for gain in gains.values()), diff(gains["оба правила"], gains["без фирм"], 1), diff(gains["3а"], gains["без фирм"], 1)])
    table(["Год", *trios, "оба правила − без фирм", "3а − без фирм"], rows)

    print("\n## По годам: оба правила минус 3а\n")
    shown = ("Работников, в среднем за год", "Продано за месяц, тыс. монет в ценах 5-го года", "Из них беднейшим 20%", "Голодных среди беднейших 20%, %", "Джини", "Доход одиночек, монет в день", "Мастеров беднее стоимости еды")
    table(["Год", *shown], [[str(y), *(diff(value("base", y), value("hiring.old", y), d, s) for value, d, s in map(metrics.get, shown))] for y in years])


def command_division(args, config):
    """Четыре мира этапа 3а.2: что изменило разделение труда, кому стало лучше и держатся ли фирмы."""
    out = args.out
    worlds = DIVISION_WORLDS if args.main else DIVISION_WORLDS | DIVISION_NUMBERS
    kinds = ("quality", "firms", "hires")
    if not args.also:
        out.mkdir(parents=True, exist_ok=True)
        stamp = hashlib.sha256(args.binary.read_bytes() + args.config.read_bytes() + str(config["seed"]).encode()).hexdigest()
        if (out / "stamp.txt").exists() and (out / "stamp.txt").read_text() != stamp:
            sys.exit(f"{out}: результаты другой сборки или других настроек, выберите новую папку")
        (out / "stamp.txt").write_text(stamp)
        for name, (_, changes) in worlds.items():
            path = out / f"{name}.toml"
            path.write_text(to_toml(changed(config, changes)))
            files = [part for kind in kinds for part in (f"--{kind}-csv", out / f"{name}-{kind}.csv")]
            jobs = {f"{name}.csv": ["--years", "30", "--seeds", str(SEEDS), "--csv", out / f"{name}.csv", *files]}
            if name in ("base", "division.old"):
                jobs = {f"{name}.txt": ["--check"], **jobs}
            for result, options in jobs.items():
                if (out / result).exists():
                    continue
                done = subprocess.run([args.binary, "--config", path, *options], capture_output=True, text=True)
                if "--check" in options:
                    (out / result).write_text(done.stdout + done.stderr)
                elif done.returncode:
                    sys.exit(f"{name}: {done.stderr or done.stdout}")
                print(f"{result}: готово", file=sys.stderr, flush=True)

    folders = [out, *([args.also] if args.also else [])]
    goods = (*GOODS, "shows", "phones", "housing", "furniture", "medicine", "lessons")
    words = dict(zip(goods, ("Еда", "Одежда", "Инструменты", "Билеты", "Телефоны", "Дом", "Мебель", "Врачи", "Учителя")))
    judged = [good for good in goods if good in ("clothes", "phones", "shows", "furniture")]
    title = lambda name: worlds[name][0]
    annual, monthly, hires = {}, {}, {}
    for name in worlds:
        found = annual[name] = {}
        for folder in folders:
            for kind in ("quality", "firms"):
                for row in read(folder / f"{name}-{kind}.csv"):
                    found.setdefault((int(row["year"]), row["name"]), {})[row["seed"]] = row["value"]
            monthly.setdefault(name, {}).update(by_seed(read(folder / f"{name}.csv")))
            hires.setdefault(name, []).extend(read(folder / f"{name}-hires.csv"))
    seeds = list(monthly["base"])
    end = max(row["day"] for row in next(iter(monthly["base"].values())))

    def around(values):
        freedom = len(values) - 1
        quantile = next(t for limit, t in T95_SMALL if freedom >= limit)
        return mean(values), quantile * statistics.stdev(values) / math.sqrt(len(values))

    def show(values, digits, scale=1, plus=False):
        """Среднее и 95% интервал. Миры, где показателя нет, пропускаем. У разниц жирным – интервал без нуля."""
        known = [value * scale for value in values if value is not None]
        if len(known) < 2:
            return "–"
        center, half = around(known)
        mark = "**" if plus and abs(center) > half else ""
        note = "" if len(known) == len(values) else f", миров {len(known)}"
        sign = "+" if plus else ""
        return f"{mark}{center:{sign}.{digits}f}{mark} ({center - half:.{digits}f}…{center + half:.{digits}f}){note}".replace("-", "−")

    def gaps(new, old):
        return [None if a is None or b is None else a - b for a, b in zip(new, old, strict=True)]

    def ratios(new, old):
        return [a / b - 1 if a and b else None for a, b in zip(new, old, strict=True)]

    def once(name, year, key, missing=0):
        return [annual[name].get((year, key), {}).get(seed, missing) for seed in seeds]

    def yearly(name, year, key):
        return [mean([r[key] or 0 for r in monthly[name][seed] if (year - 1) * YEAR < r["day"] <= year * YEAR]) for seed in seeds]

    def average(name, year, key, digits, scale=1):
        values = [value for value in once(name, year, key, None) if value is not None]
        return f"{mean(values) * scale:.{digits}f}" if values else "–"

    def kept(name, first, last, good=None):
        found = {seed: [] for seed in seeds}
        for row in hires[name]:
            if first <= (row["day"] - 1) // YEAR + 1 <= last and row["day"] + 180 <= end and good in (None, row["good"]):
                found[row["seed"]].append(row["days"] is None or row["days"] >= 180)
        return [mean(values) if values else None for values in found.values()]

    base_prices = {good: mean(yearly("division.no_firms", 5, f"{good}_price")) for good in goods}
    total = lambda columns: [sum(values) / COIN for values in zip(*columns)]
    sold_of = lambda n, y, good: [base_prices[good] * units / COIN for units in yearly(n, y, f"{good}_sales")]
    sold = lambda n, y: [sum(values) for values in zip(*(sold_of(n, y, good) for good in goods))]
    by_fifth = lambda n, y, fifth: total([price * units / 12 for units in once(n, y, f"{good}_sold_fifth{fifth}")] for good, price in base_prices.items())

    def level_of_prices(n, y):
        """Во сколько раз дешевле или дороже 5-го года без фирм стоит то, что в этом мире покупают."""
        paid = total([price * units for price, units in zip(yearly(n, y, f"{good}_price"), yearly(n, y, f"{good}_sales"))] for good in goods)
        return [a / b for a, b in zip(paid, sold(n, y))]

    def real(n, y, key):
        """Доход в ценах 5-го года: монеты в разных мирах стоят по-разному."""
        return [None if income is None else income / COIN / level for income, level in zip(once(n, y, key, None), level_of_prices(n, y))]

    metrics = {
        "Фирм с работниками": (lambda n, y: once(n, y, "firms"), 1, 1),
        "Из них от двух работников": (lambda n, y: once(n, y, "teams"), 1, 1),
        "В самой большой работников": (lambda n, y: once(n, y, "largest"), 1, 1),
        "Работников, в среднем за год": (lambda n, y: once(n, y, "days_hired"), 1, 1),
        "Каждый в фирме успевает больше, раз": (lambda n, y: once(n, y, "speedup", None), 2, 1),
        "Безработных, %": (lambda n, y: once(n, y, "jobless"), 2, 100),
        "Осталось через полгода, % нанятых за 8 лет до этого": (lambda n, y: kept(n, y - 8, y - 1), 1, 100),
        "Доля зарплат в выручке фирм, %": (lambda n, y: once(n, y, "wage_share", None), 1, 100),
        "Зарплаты к тому, что приносят работники, %": (lambda n, y: once(n, y, "wage_to_contribution", None), 1, 100),
        "Куплено за месяц, тыс. монет в ценах 5-го года": (sold, 1, 0.001),
        "Из них беднейшими 20%": (lambda n, y: by_fifth(n, y, 1), 2, 0.001),
        "Богатейшими 20%": (lambda n, y: by_fifth(n, y, 5), 1, 0.001),
        "Голодных, %": (lambda n, y: yearly(n, y, "hungry_share"), 2, 100),
        "Голодных среди беднейших 20%, %": (lambda n, y: once(n, y, "hungry_fifth1"), 2, 100),
        "Голодных одиночек, %": (lambda n, y: once(n, y, "hungry_masters"), 2, 100),
        "Голодных работников, %": (lambda n, y: once(n, y, "hungry_hired", None), 2, 100),
        "Джини": (lambda n, y: yearly(n, y, "money_gini"), 3, 1),
        "У богатых 10%, % денег": (lambda n, y: yearly(n, y, "top10_money_share"), 1, 100),
        "Доход одиночек, монет в день": (lambda n, y: once(n, y, "income_masters"), 3, 1 / COIN),
        "Доход работников, монет в день": (lambda n, y: once(n, y, "income_hired", None), 3, 1 / COIN),
        "Доход владельцев, монет в день": (lambda n, y: once(n, y, "income_owners", None), 2, 1 / COIN),
        "Доход одиночек в ценах 5-го года": (lambda n, y: real(n, y, "income_masters"), 1, 1),
        "Доход работников в ценах 5-го года": (lambda n, y: real(n, y, "income_hired"), 1, 1),
        "Цены к 5-му году": (level_of_prices, 4, 1),
        "Мастеров беднее стоимости еды": (lambda n, y: yearly(n, y, "poor_masters"), 1, 1),
    }
    solo = "division.no_firms"
    print("Парные разницы на одних и тех же seed, в скобках 95% интервал. Жирным – интервал не включает ноль.")
    if not args.also:
        for name in ("base", "division.old"):
            print(f"\n## Критерии (10 лет), {title(name)}\n")
            text = (out / f"{name}.txt").read_text()
            print("\n".join(line for line in text.splitlines() if re.match(r"^(да|нет|НЕТ)\s|^дополнительно|^Внимание|^Выполнено", line)))
    pairs = (("base", "division.old"), ("base", solo), ("division.old", solo), ("division.steady", "base"))
    # Без фирм этих показателей нет или ядро их не считает.
    only_firms = ("Фирм", "Из них от", "В самой", "Работников", "Каждый", "Безраб", "Осталось", "Доля зарплат", "Зарплаты", "Голодных раб", "Доход раб", "Доход влад", "Мастеров бед")
    for year in (10, 30):
        print(f"\n## {year}-й год\n")
        rows = []
        for word, (value, digits, scale) in metrics.items():
            is_solo = not word.startswith(only_firms)
            levels = [show(value(n, year), digits, scale) if n != solo or is_solo else "–" for n in DIVISION_WORLDS]
            changes = [show(gaps(value(a, year), value(b, year)), digits, scale, plus=True) if b != solo or is_solo else "–" for a, b in pairs]
            rows.append([word, *levels, *changes])
        table(["", *map(title, DIVISION_WORLDS), *(f"{title(a)} − {title(b)}" for a, b in pairs)], rows)

    years = (2, 5, 10, 15, 20, 25, 30)
    print("\n## По годам, 3а.2 − 3а.1 и 3а.2 − без фирм\n")
    shown = ("Работников, в среднем за год", "Куплено за месяц, тыс. монет в ценах 5-го года", "Из них беднейшими 20%", "Голодных среди беднейших 20%, %", "Джини", "Доход одиночек в ценах 5-го года")
    table(["Минус", "Год", *shown], [[title(b), str(y), *("–" if b == solo and w.startswith("Работников") else show(gaps(metrics[w][0]("base", y), metrics[w][0](b, y)), *metrics[w][1:], plus=True) for w in shown)] for b in ("division.old", solo) for y in years])
    print("\nПокупки по товарам, тыс. монет за месяц в ценах 5-го года.\n")
    table(["Год", "Мир", *words.values()], [[str(y), title(n), *(f"{mean(sold_of(n, y, g)) / 1000:.1f}" for g in goods)] for y in (10, 30) for n in DIVISION_WORLDS])
    table(["Год", "Минус", *words.values()], [[str(y), title(b), *(show(gaps(sold_of("base", y, g), sold_of(b, y, g)), 1, 0.001, plus=True) for g in goods)] for y in (10, 30) for b in ("division.old", solo)])

    print("\n## Цены вещи качества 1, % к другому миру\n")
    def price(n, y, good):
        prices = yearly(n, y, f"{good}_price")
        return [p / q if q else None for p, q in zip(prices, yearly(n, y, f"{good}_quality"))] if good in judged else prices
    table(["Год", "К миру", *words.values()], [[str(y), title(b), *(show(ratios(price("base", y, g), price(b, y, g)), 1, 100, plus=True) for g in goods)] for y in (10, 20, 30) for b in ("division.old", solo)])

    print("\n## Сколько продают 10 крупнейших продавцов, %\n")
    table(["Год", "Мир", *words.values()], [[str(y), title(n), *(average(n, y, f"top10_sellers_{g}", 1, 100) for g in goods)] for y in (10, 20, 30) for n in worlds])
    print("\nРазница, п. п.\n")
    top = lambda n, y, g: once(n, y, f"top10_sellers_{g}")
    table(["Год", "Разница", *words.values()], [[str(y), f"{title(a)} − {title(b)}", *(show(gaps(top(a, y, g), top(b, y, g)), 1, 100, plus=True) for g in goods)] for y in (10, 20, 30) for a, b in pairs])
    print("\nСколько продают фирмы, %.\n")
    table(["Год", "Мир", *words.values()], [[str(y), title(n), *(average(n, y, f"sold_by_firms_{g}", 1, 100) for g in goods)] for y in (10, 20, 30) for n in worlds if n != solo])

    hiring = [name for name in worlds if name != solo]
    print("\n## Фирмы по годам: фирм / работников\n")
    shown = [good for good in goods if good != "shows"]
    table(["Мир", "Год", "всего", *(words[g] for g in shown)], [[title(n), str(y), f"{average(n, y, 'firms', 1)} / {average(n, y, 'hired', 1)}", *(f"{average(n, y, f'firms_{g}', 1)} / {average(n, y, f'hired_{g}', 1)}" for g in shown)] for n in hiring for y in years])
    sizes = {"1": "1", "2_4": "2–4", "5_9": "5–9", "10_14": "10–14", "15_20": "15–20"}
    table(["Мир", "Год", *sizes.values(), "в самой большой"], [[title(n), str(y), *(average(n, y, f"size_{key}", 2) for key in sizes), average(n, y, "largest", 1)] for n in hiring for y in (10, 20, 30)])
    print("\nЗакрытия за год и сколько дней прожили закрывшиеся.\n")
    closed = {"разорились": "bankrupt", "невыгодны владельцу": "unprofitable", "остались без людей": "deserted", "никого не наняли": "never_hired"}
    rows = []
    for n in hiring:
        for first, last in ((2, 10), (11, 20), (21, 30)):
            span = range(first, last + 1)
            counts = [mean([mean(once(n, y, f"closed_{key}")) for y in span]) for key in closed.values()]
            ended = [(sum(once(n, y, f"closed_{key}")[i] for key in list(closed.values())[:3]), once(n, y, "closed_days")[i]) for y in span for i in range(len(seeds))]
            days = sum(count * lived for count, lived in ended) / max(sum(count for count, _ in ended), 1)
            rows.append([title(n), f"{first}–{last}", *(f"{count:.2f}" for count in counts), f"{days:.0f}"])
    table(["Мир", "Годы", *closed, "дней"], rows)

    print("\n## Надолго ли нанимают\n\nДоля оставшихся через полгода, %, и число наймов во всех мирах.\n")
    spans = ((2, 9), (10, 19), (20, 29))
    ours = lambda n, first, last, good=None: [r for r in hires[n] if first <= (r["day"] - 1) // YEAR + 1 <= last and good in (None, r["good"])]
    table(["Годы", "Товар", *map(title, hiring)], [[f"{a}–{b}", words.get(g, "все"), *(f"{show(kept(n, a, b, g), 0, 100)}; {len(ours(n, a, b, g))}" for n in hiring)] for a, b in spans for g in (None, "clothes", "tools", "housing")])
    print("\nПочему ушли раньше полугода, % всех наймов.\n")
    reasons = {"товар залежался": "stale", "не окупались": "loss", "фирма закрылась": "closed", "в своё дело": "own_business", "в другую фирму": "other_firm"}
    left = lambda n, a, b: [f"{100 * mean([r['reason'] == key and r['days'] < 180 for r in ours(n, a, b)]):.0f}" if ours(n, a, b) else "–" for key in reasons.values()]
    table(["Мир", "Годы", *reasons], [[title(n), f"{a}–{b}", *left(n, a, b)] for n in hiring for a, b in spans])

    print("\n## Почему пропадают фирмы\n\nМастера без фирмы, в среднем за месяц: что мешает нанять.\n")
    barriers = {"не разбирают": "no_demand", "не окупится": "does_not_pay", "мало денег": "no_money", "ничего": "ready"}
    for n in ("division.old", "base"):
        print(f"\n{title(n)}\n")
        table(["Товар", "Год", *barriers, "наймов в год", "работников"], [[words[g], str(y), *(f"{mean(once(n, y, f'barrier_{key}_{g}')):.1f}" for key in barriers.values()), f"{len(ours(n, y, y, g)) / len(seeds):.1f}", average(n, y, f"hired_{g}", 1)] for g in ("clothes", "tools", "housing") for y in years])
        cases = {"вклад к ставке": ("worth", 2, 1), "окупается, %": ("pays_as_is", 0, 100), "с местом мастера": ("pays_own_place", 0, 100), "если продать всё": ("pays_all_sold", 0, 100), "с силой мастера": ("pays_own_strength", 0, 100)}
        table(["Товар", "Год", *cases], [[words[g], str(y), *(average(n, y, f"newcomer_{key}_{g}", d, scale) for key, d, scale in cases.values())] for g in ("clothes", "tools", "housing") for y in years])

    if not args.main:
        print("\n## Чувствительность к выигрышу\n")
        table(["", "Год", *map(title, ("division.half", "base", "division.double")), "вдвое меньше − 3а.2", "вдвое больше − 3а.2"], [[word, str(y), *(show(value(n, y), digits, scale) for n in ("division.half", "base", "division.double")), *(show(gaps(value(n, y), value("base", y)), digits, scale, plus=True) for n in DIVISION_NUMBERS)] for word, (value, digits, scale) in metrics.items() for y in (10, 30)])


def command_neighbours(args, config):
    """Разведочные меры: критерий 10 они не заменяют, а помогают понять его результат."""
    side = math.ceil(math.sqrt(config["population"]))
    appeared = config["phones"]["available_from"] - 1
    windows, days = (30, 60, 120, 180), (90, 180, 270, 360, 720)
    names = list(TREND_WORLDS)[:5]
    results = {}
    for name in names:
        path = args.out / f"{name}-years.csv"
        command = [args.binary, "--config", args.out / f"{name}.toml", "--years", "4", "--seeds", str(SEEDS)]
        subprocess.run([*command, "--bots-csv", path], check=True, capture_output=True)
        worlds = results[name] = {}
        for rows in by_seed([row for row in read(path) if row["year"] == 4]).values():
            bought = [row["first_phone"] or math.inf for row in sorted(rows, key=lambda row: row["bot"])]
            # Восемь соседей на карте, без круга общения: мера не зависит от того, кто с кем знаком.
            near = [
                (bought[a], bought[b])
                for a in range(len(bought))
                for dx, dy in ((1, 0), (-1, 1), (0, 1), (1, 1))
                if 0 <= a % side + dx < side and (b := a + dx + side * dy) < len(bought)
            ]
            buyers = sorted(day for day in bought if day < math.inf)
            pairs = [abs(a - b) for a, b in near if max(a, b) < math.inf]
            for window in windows:
                close = sum(bisect.bisect_right(buyers, day + window) - i - 1 for i, day in enumerate(buyers))
                usual = close / math.comb(len(buyers), 2)
                worlds.setdefault(f"купили с разницей до {window} дней", []).append(mean([gap <= window for gap in pairs]) / usual)
            for day in days:
                own = lambda first: first <= appeared + day
                both = mean([own(a) and own(b) for a, b in near])
                share = mean([own(first) for first in bought])
                chance = share * (share * len(bought) - 1) / (len(bought) - 1)
                worlds.setdefault(f"оба уже купили к {day}-му дню", []).append(both / chance)
    print("Во сколько раз чаще, чем у случайной пары, это бывает у соседей по карте. 1 – соседство ни при чём.")
    rows = []
    for text in results["base"]:
        cells = []
        for name in names:
            center, half, _ = interval(results[name][text])
            cells.append(f"{center:.3f} (от {center - half:.3f} до {center + half:.3f})")
        gap = show_gap(results["base"][text], results["trend.no_envy"][text], 3)
        rows.append([text, *cells, gap])
    table(["", *(TREND_WORLDS[name][0] for name in names), "с завистью минус без неё"], rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("command", choices=("run", "table", "compare", "traits", "ambition", "movers", "trends", "neighbours", "rework", "growth", "quality", "money", "home", "care", "trade", "firms", "hiring", "division"))
    parser.add_argument("--out", type=Path, default=ROOT / "out/calibration", help="папка результатов")
    parser.add_argument("--config", type=Path, default=ROOT / "configs/default.toml")
    parser.add_argument("--binary", type=Path, default=ROOT / "target/release/economy")
    parser.add_argument("--only", help="части имён вариантов через запятую")
    parser.add_argument("--seconds", type=float, help="не начинать новый вариант позже этого времени")
    parser.add_argument("--variant", default="base", help="какой вариант разбирать в traits")
    parser.add_argument("--seed", type=int, help="первый seed вместо указанного в настройках")
    parser.add_argument("--main", action="store_true", help="division: только четыре главных мира")
    parser.add_argument("--also", type=Path, help="division: сложить с готовыми мирами другой папки, ничего не считая")
    args = parser.parse_args()
    config = tomllib.loads(args.config.read_text())
    if args.seed is not None:
        config["seed"] = args.seed
    commands = {
        "run": command_run,
        "table": command_table,
        "compare": command_compare,
        "traits": command_traits,
        "ambition": command_ambition,
        "movers": command_movers,
        "trends": command_trends,
        "neighbours": command_neighbours,
        "rework": command_rework,
        "growth": command_growth,
        "quality": command_quality,
        "money": command_money,
        "home": command_home,
        "care": command_care,
        "trade": command_trade,
        "firms": command_firms,
        "hiring": command_hiring,
        "division": command_division,
    }
    commands[args.command](args, config)


if __name__ == "__main__":
    main()
