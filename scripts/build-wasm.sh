#!/usr/bin/env bash
# Собирает ядро в WebAssembly и кладёт привязки в web/src/wasm.
set -euo pipefail
cd "$(dirname "$0")/.."

version=$(sed -n 's/^wasm-bindgen = "=\(.*\)"$/\1/p' crates/wasm/Cargo.toml)
bindgen=.tools/bin/wasm-bindgen
if [[ "$("$bindgen" --version 2>/dev/null || true)" != "wasm-bindgen $version" ]]; then
  cargo install wasm-bindgen-cli --version "$version" --locked --root .tools
fi

cargo build --release --locked -p economy-wasm --target wasm32-unknown-unknown
"$bindgen" --target web --out-dir web/src/wasm \
  "${CARGO_TARGET_DIR:-target}/wasm32-unknown-unknown/release/economy_wasm.wasm"
