# The compiler for the workshop of the site: crates/play as WebAssembly, packed into site/static/play. usage: bash tools/scripts/play.sh
set -e; cd "$(dirname "$0")/../.."; T="${CARGO_TARGET_DIR:-target}"
cargo build --profile web --target wasm32-unknown-unknown -p zurvan-play
gzip -9nc "$T/wasm32-unknown-unknown/web/zurvan_play.wasm" > site/static/play/compiler.bin
cp crates/zurvan/web/runtime-patterns.wasm.gz site/static/play/runtime.bin; cp crates/zurvan/web/zurvan.js site/static/play/
python tools/scripts/site_data.py
