# Симулятор экономики

Лаборатория для вопросов «Что будет, если…?»: боты, фирмы и государства живут по простым правилам, а макроэффекты возникают сами.

Сейчас в ядре есть правила этапов 1, 2а, 2б, 2в, 2в.1 и 2д.1: ремесленники делают еду, одежду, инструменты и телефоны, артисты выступают, все торгуют, меняют цены и профессии. Телефон появляется в начале 3-го года, и мода на него складывается из решений отдельных ботов. Мастера растут: набираются опыта, собирают машины и становятся известнее. Одежда, телефоны и выступления бывают простыми и дорогими: покупатель выбирает по своему кошельку, а мастер сам ищет, что выгоднее делать. У каждого есть дом, который изнашивается: его чинят и достраивают строители, а столяры делают для него мебель.

В браузере видны графики цен, выпуска, профессий и доли владельцев телефонов, а также сравнение ботов по решимости, амбициозности и завистливости. Отдельные графики показывают, сколько мастеров делает 80% каждого товара, их опыт, машины и самый большой зал, качество и цену простых и дорогих вещей, что покупают богатые и бедные, размер их домов, сколько у них мебели и сколько денег тратят за день. Карту можно раскрасить по профессии, по опыту, по тому, у кого есть телефон, по тому, насколько он хорош, и по размеру дома. Нажмите на кубик или введите номер, чтобы увидеть карточку бота.

- [Описание механик](docs/design.md)
- [Открытые вопросы](docs/open-questions.md)
- [Журнал решений](docs/decisions.md)
- Отчёты: [этап 1](docs/reports/stage-1-calibration.md), [этап 2а, мода на телефон](docs/reports/stage-2a-trends.md), [этап 2б, развитие мастера](docs/reports/stage-2b-growth.md), [этап 2в, качество](docs/reports/stage-2c-quality.md), [этап 2в.1, движение денег](docs/reports/stage-2c1-money.md), [этап 2д.1, дом и мебель](docs/reports/stage-2d1-home.md)

## Запуск

Нужны Rust (через rustup), Node 24 и pnpm.

Интерфейс в браузере:

```bash
cd web
pnpm install
pnpm wasm   # повторять после изменений в Rust
pnpm dev
```

Серия из 20 прогонов по 10 лет без графики:

```bash
cargo run --release -p economy-runner -- --years 10 --seeds 20 --csv out/runs.csv
```

Проверка критериев готовности этапа 2д.1 (20 seed по 10 лет, те же миры без зависти, без развития, без качества и без домов с мебелью и они же за 30 лет, около двух минут). Критерий 10 печатается для справки, код выхода 1, если не выполнен любой другой. Сейчас не выполнены 3, 6 (около 5 секунд, зависит от машины), 7, 13 и 14, причины – в отчёте `docs/reports/stage-2d1-home.md`:

```bash
cargo run --release -p economy-runner -- --check
```

Опыты с домом и мебелью: десять миров по 10 лет и пять по 30, около 10 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py home --out out/home
python3 scripts/calibrate.py home --out out/home-901 --seed 901   # проверка на других seed
```

Опыты с деньгами: десять миров по 10 лет и четыре по 30, около 8 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py money --out out/money
python3 scripts/calibrate.py money --out out/money-801 --seed 801   # проверка на других seed
```

На что тратят и откуда получают деньги богатейшие 10% и остальные и сколько мастеров продают богатым, по годам:

```bash
cargo run --release -p economy-runner -- --years 10 --seeds 20 --wealth-csv out/wealth.csv
```

Опыты с качеством: десять миров на одних и тех же 20 seed, около 4 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py quality --out out/quality
python3 scripts/calibrate.py quality --out out/quality-601 --seed 601   # проверка на других seed
```

Опыты с развитием: шесть миров на одних и тех же 20 seed, около 10 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py growth --out out/growth
python3 scripts/calibrate.py growth --out out/growth-401 --seed 401   # проверка на других seed
```

Опыты с модой: десять миров на одних и тех же 20 seed, таблицы с 95% интервалами. Занимает 10–15 минут, нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py trends --out out/trends
python3 scripts/calibrate.py rework --out out/rework   # голод мастеров и новость от знакомых, около 20 минут
```

## Проверки

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web && pnpm lint && pnpm typecheck && pnpm test
```
