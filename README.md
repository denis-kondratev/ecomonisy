# Симулятор экономики

Лаборатория для вопросов «Что будет, если…?»: боты, фирмы и государства живут по простым правилам, а макроэффекты возникают сами.

Сейчас в ядре есть правила этапа 1: ремесленники делают еду, одежду и инструменты, торгуют, меняют цены и профессии. В браузере видны графики цен, их разброса между продавцами, выпуска и профессий, а также сравнение ботов по решимости и амбициозности.

- [Описание механик](docs/design.md)
- [Открытые вопросы](docs/open-questions.md)
- [Журнал решений](docs/decisions.md)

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

Проверка критериев готовности этапа 1 (20 seed по 10 лет). Код выхода 1, если хотя бы один не выполнен:

```bash
cargo run --release -p economy-runner -- --check
```

## Проверки

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cd web && pnpm lint && pnpm typecheck && pnpm test
```
