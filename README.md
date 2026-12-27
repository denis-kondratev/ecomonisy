# Симулятор экономики

Лаборатория для вопросов «Что будет, если…?»: боты, фирмы и государства живут по простым правилам, а макроэффекты возникают сами.

Сейчас в ядре есть правила этапов 1, 2а, 2б, 2в, 2в.1, 2д.1, 2д.2 и 2г: ремесленники делают еду, одежду, инструменты и телефоны, артисты выступают, все торгуют, меняют цены и профессии. Телефон появляется в начале 3-го года, и мода на него складывается из решений отдельных ботов. Мастера растут: набираются опыта, собирают машины и становятся известнее. Одежда, телефоны и выступления бывают простыми и дорогими: покупатель выбирает по своему кошельку, а мастер сам ищет, что выгоднее делать. У каждого есть дом, который изнашивается: его чинят и достраивают строители, а столяры делают для него мебель. Боты болеют и платят врачам, берут уроки у учителей, копят запас денег и останавливаются на разных уровнях жизни: у каждого свой личный потолок. Мир состоит из 16 сёл со своими рынками, ценами и землёй: за далёкой покупкой надо ехать, а торговцы возят товар туда, где он дороже, и сближают цены.

В браузере видны графики цен, выпуска, профессий и доли владельцев телефонов, а также сравнение ботов по решимости, амбициозности, завистливости, бережливости и личному потолку. Отдельные графики показывают, сколько мастеров делает 80% каждого товара, их опыт, машины и самый большой зал, качество и цену простых и дорогих вещей, что покупают богатые и бедные, размер их домов, сколько у них мебели, их уровень жизни, запас и болезни, а также сколько денег тратят за день, как расходятся цены между сёлами и сколько перепродают торговцы. Карту можно раскрасить по профессии, по опыту, по тому, у кого есть телефон, по тому, насколько он хорош, по размеру дома, по уровню жизни, по селу и по местной цене товара. Нажмите на кубик или введите номер, чтобы увидеть карточку бота.

- [Описание механик](docs/design.md)
- [Открытые вопросы](docs/open-questions.md)
- [Журнал решений](docs/decisions.md)
- Отчёты: [этап 1](docs/reports/stage-1-calibration.md), [этап 2а, мода на телефон](docs/reports/stage-2a-trends.md), [этап 2б, развитие мастера](docs/reports/stage-2b-growth.md), [этап 2в, качество](docs/reports/stage-2c-quality.md), [этап 2в.1, движение денег](docs/reports/stage-2c1-money.md), [этап 2д.1, дом и мебель](docs/reports/stage-2d1-home.md), [этап 2д.2, здоровье, учёба, запас и потолок](docs/reports/stage-2d2-care.md), [этап 2г, расстояния и торговцы](docs/reports/stage-2g-trade.md)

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

Проверка критериев готовности этапа 2г (20 seed по 10 лет, те же миры без зависти, без развития, без качества, без домов с мебелью, без уроков и без торговцев и полный мир за 30 лет, около двух минут). Критерий 10 печатается для справки, код выхода 1, если не выполнен любой другой. Сейчас не выполнены 3, 6, 7, 13 и 25. Критерий 6 (5,7–6,1 секунды) зависит от машины. Причины – в отчёте `docs/reports/stage-2g-trade.md`:

```bash
cargo run --release -p economy-runner -- --check
```

Опыты с расстояниями и торговцами: восемь миров по 30 лет и шесть по 10, около 17 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py trade --out out/trade
python3 scripts/calibrate.py trade --out out/trade-1301 --seed 1301   # проверка на других seed
```

Сёла и торговцы по годам – разброс цен, рейсы, завоз, деньги сёл:

```bash
cargo run --release -p economy-runner -- --years 10 --seeds 20 --trade-csv out/trade.csv
```

Опыты со здоровьем, учёбой, запасом и потолком: семь миров по 30 лет и шесть по 10, около 10 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py care --out out/care
python3 scripts/calibrate.py care --out out/care-1001 --seed 1001   # проверка на других seed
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
