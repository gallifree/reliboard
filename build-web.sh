#!/usr/bin/env bash
# Builds the web version in crates/web/www, to be served by any web server.
# Needs `cargo install wasm-bindgen-cli`, in the version of Cargo.lock.
set -euo pipefail
cd "$(dirname "$0")"

target=wasm32-unknown-unknown
if command -v rustup >/dev/null && ! rustup target list --installed | grep -qx "$target"; then
    rustup target add "$target"
fi
cargo build --release --target "$target" --package keyboard-web
wasm-bindgen --target web --no-typescript --out-dir crates/web/www/pkg \
    "${CARGO_TARGET_DIR:-target}/$target/release/keyboard_web.wasm"
echo "Now: python3 -m http.server --directory crates/web/www"
