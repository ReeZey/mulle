#!/usr/bin/env bash
# Rebuild the patched DirPlayer VM (third_party/dirplayer-rs, branch mulle-fixes,
# based on v0.8.1) and install it into player/.
#
# Only the .wasm is rebuilt; the prebuilt v0.8.1 web frontend is kept. Its JS glue
# matches the new wasm except for three crate-hash suffixes in closure symbol
# names, which this script rewrites in player/static/js/main.*.js.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
VM="$ROOT/third_party/dirplayer-rs/vm-rust"
JS="$(ls "$ROOT"/player/static/js/main.*.js | grep -v '\.map$')"
WASM="$(ls "$ROOT"/player/static/media/vm_rust_bg.*.wasm)"

cd "$VM"
cargo build --release --target wasm32-unknown-unknown
wasm-bindgen --target web --out-dir pkg target/wasm32-unknown-unknown/release/vm_rust.wasm

# Crate hashes the new glue uses, by crate (wasm_bindgen, core, web_sys).
new_hash() { grep -oE "_${1}_[0-9a-f]{15,16}___" pkg/vm_rust.js | head -1 | sed -E "s/_${1}_([0-9a-f]+)___/\1/"; }
old_hash() { grep -oE "_${1}_[0-9a-f]{15,16}___" "$JS" | head -1 | sed -E "s/_${1}_([0-9a-f]+)___/\1/"; }
for crate in wasm_bindgen core web_sys; do
  o="$(old_hash "$crate")"; n="$(new_hash "$crate")"
  if [ -n "$o" ] && [ -n "$n" ] && [ "$o" != "$n" ]; then
    sed -i "s/$o/$n/g" "$JS"
    echo "glue: $crate $o -> $n"
  fi
done

cp pkg/vm_rust_bg.wasm "$WASM"
echo "installed $(basename "$WASM") ($(stat -c %s "$WASM") bytes)"
