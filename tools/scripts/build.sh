#!/bin/bash
# release programs for both systems into dist/
cd /e/Zurvan/tools && . ./env.sh && cd .. && export CARGO_TARGET_DIR=E:/Zurvan/target/rel PYTHONUTF8=1
python tools/scripts/zrun.py -- cargo build --release --message-format short 2>&1 | grep -E "^error|^crates.*error|zrun"; [ ${PIPESTATUS[0]} = 0 ] || exit 1
python tools/scripts/zrun.py -- cargo build --release --target x86_64-unknown-linux-musl --message-format short 2>&1 | grep -E "^error|^crates.*error|zrun"; [ ${PIPESTATUS[0]} = 0 ] || exit 1
cp target/rel/release/zurvan.exe dist/zurvan.exe && cp target/rel/x86_64-unknown-linux-musl/release/zurvan dist/zurvan-linux-x64 && ls -la dist | tail -2; echo BUILT
