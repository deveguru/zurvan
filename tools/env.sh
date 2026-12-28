# source this file: everything stays inside E:\Zurvan\tools
T=E:/Zurvan/tools
export RUSTUP_HOME=$T/rustup CARGO_HOME=$T/cargo CARGO_TARGET_DIR=E:/Zurvan/target
export PATH="/e/Zurvan/tools/cargo/bin:/e/Zurvan/tools/zig:/e/Zurvan/tools/qemu:$PATH:/e/Zurvan/tools/w64devkit/bin"
export ZIG_GLOBAL_CACHE_DIR=E:/Zurvan/target/zig-cache ZIG_LOCAL_CACHE_DIR=E:/Zurvan/target/zig-cache
export CC_x86_64_unknown_linux_musl=$T/bin/zcc.exe AR_x86_64_unknown_linux_musl=$T/bin/zar.exe
export CARGO_TARGET_X86_64_UNKNOWN_LINUX_MUSL_LINKER=rust-lld
