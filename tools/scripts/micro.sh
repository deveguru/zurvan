#!/bin/bash
# the two smallest runtimes for Linux, from any system: micro.sh OUTFOLDER
set -e; cd "$(dirname "$0")/../.."; O=$1; mkdir -p "$O"; export RUSTFLAGS="-C relocation-model=static -C linker=rust-lld -C linker-flavor=ld.lld -C link-self-contained=no" CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/micro"
for f in micro lite; do cargo build --locked --profile micro -p zurvan-micro $([ $f = lite ] && echo --features lite) --target x86_64-unknown-linux-musl; cp "$CARGO_TARGET_DIR/x86_64-unknown-linux-musl/micro/zurvan-micro" "$O/$f"; done; ls -la "$O"
