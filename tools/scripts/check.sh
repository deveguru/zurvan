#!/bin/bash
# Real check of every tool. usage: check.sh win|linux
cd /e/Zurvan/tools && . ./env.sh && cd probe || exit 1
if [ "$1" = win ]; then CARGO_TARGET_DIR=E:/Zurvan/target/win python ../scripts/zrun.py -- cargo build && /e/Zurvan/target/win/debug/probe.exe; echo "win exit $?"
else CARGO_TARGET_DIR=E:/Zurvan/target/linux python ../scripts/zrun.py -- cargo build --release --target x86_64-unknown-linux-musl && ls -la /e/Zurvan/target/linux/x86_64-unknown-linux-musl/release/probe && python ../scripts/run_linux.py E:/Zurvan/target/linux/x86_64-unknown-linux-musl/release/probe; echo "linux exit $?"; fi
