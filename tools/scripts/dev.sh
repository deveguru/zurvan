#!/bin/bash
# build (debug) and run all language checks
cd /e/Zurvan/tools && . ./env.sh && cd .. && export CARGO_TARGET_DIR=E:/Zurvan/target/win PYTHONUTF8=1
python tools/scripts/zrun.py -- cargo build --message-format short > target/dev.log 2>&1 || { grep -E "^crates.*error|^error|zrun" target/dev.log | head -${1:-25}; exit 1; }
grep "warning" target/dev.log | head -5; python tests/run.py
