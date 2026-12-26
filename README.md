# Симулятор экономики

Лаборатория для вопросов «Что будет, если…?»: боты, фирмы и государства живут по простым правилам, а макроэффекты возникают сами.

Сейчас в ядре есть правила этапов 1, 2а и 2б: ремесленники делают еду, одежду, инструменты и телефоны, артисты выступают, все торгуют, меняют цены и профессии. Телефон появляется в начале 3-го года, и мода на него складывается из решений отдельных ботов. Мастера растут: набираются опыта, собирают машины и становятся известнее.

В браузере видны графики цен, выпуска, профессий и доли владельцев телефонов, а также сравнение ботов по решимости, амбициозности и завистливости. Отдельные графики показывают, сколько мастеров делает 80% каждого товара, их опыт, машины и самый большой зал. Карту можно раскрасить по профессии, по опыту или по тому, у кого есть телефон.

- [Описание механик](docs/design.md)
- [Открытые вопросы](docs/open-questions.md)
- [Журнал решений](docs/decisions.md)
- Отчёты: [этап 1](docs/reports/stage-1-calibration.md), [этап 2а, мода на телефон](docs/reports/stage-2a-trends.md), [этап 2б, развитие мастера](docs/reports/stage-2b-growth.md)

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

Проверка критериев готовности этапа 2б (20 seed по 10 лет, те же миры без зависти и без развития, около минуты). Критерий 10 печатается для справки, код выхода 1, если не выполнен любой другой. Сейчас не выполнены 2, 3, 7 и 13, причины – в отчёте `docs/reports/stage-2b-growth.md`:

```bash
cargo run --release -p economy-runner -- --check
```

Опыты с развитием: шесть миров на одних и тех же 20 seed, около 4 минут. Нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py growth --out out/growth
python3 scripts/calibrate.py growth --out out/growth-401 --seed 401   # проверка на других seed
```

Опыты с модой: десять миров на одних и тех же 20 seed, таблицы с 95% интервалами. Занимает 3–4 минуты, нужен Python 3.11 или новее:

```bash
cargo build --release -p economy-runner
python3 scripts/calibrate.py trends --out out/trends
python3 scripts/calibrate.py rework --out out/rework   # голод мастеров и новость от знакомых, 5–6 минут
```

## Проверки

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web && pnpm lint && pnpm typecheck && pnpm test
```
