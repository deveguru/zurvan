#!/bin/bash
# release programs for both systems into dist/, then real checks of exactly those files
cd /e/Zurvan/tools && . ./env.sh && cd .. && export CARGO_TARGET_DIR=E:/Zurvan/target/rel PYTHONUTF8=1
bash tools/scripts/build.sh || exit 1
python tests/run.py E:/Zurvan/dist/zurvan.exe
dist/zurvan.exe build target/lin.zur -o target/lin_app --target linux && python tools/scripts/run_linux.py E:/Zurvan/target/lin_app qemu64; echo "linux exit $?"
