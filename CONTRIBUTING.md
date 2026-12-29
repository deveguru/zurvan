# Working on Zurvan

Thank you for looking under the hood. Everything here is open source under [MIT or Apache 2.0](LICENSE.md), and everybody may take part.

## Good places to begin

| You like | Look at |
|---|---|
| Writing Zurvan | a library marked “in part” or “planned” in [docs/libraries.md](docs/libraries.md); they are plain Zurvan files in `crates/zurvan/src/lib/` |
| Protocols and services | a description for `examples/gateways`, or a package of your own (`zurvan pack`) |
| Compilers | machine code for ARM64, or one of the four tests in `bench/` where Rust is still faster |
| Words | the guide in another language, a clearer error message |

Open an issue before a large change, so nobody works twice. Small ones can come as a pull request at once: fork, branch, a test that fails without your change, then the change.

## Build

Rust 1.101 or newer is all you need.

```
cargo build --release
python tests/run.py target/release/zurvan        # every check of the language
python tests/fuzz.py target/release/zurvan 200 1 # random programs on both engines
cargo test --lib                                 # the core: memory, maps, texts
```

The browser runtime is a prebuilt file, `crates/zurvan/web/runtime.wasm.gz`. After a change in `crates/core`, `rt.rs`, `native.rs` or `web.rs`, build it again:

```
rustup target add wasm32-unknown-unknown
python tools/scripts/page.py
```

## How a program becomes machine code

| Step | File |
|---|---|
| text to words, words to a tree | `lex.rs`, `parse.rs` |
| `tool`, `agent` and `route` become ordinary code | `expand.rs` |
| types, effects, unused errors | `check.rs` |
| tree to register code, with exact ownership | `lower.rs` |
| better register code | `opt.rs` |
| x86-64 machine code | `x64.rs` |
| WebAssembly | `wasm.rs` |
| the reference engine | `vm.rs` |
| the finished file, and which runtime it gets | `image.rs`; the runtimes are `crates/tiny` and `crates/micro` |

## Rules

1. **Two engines, one answer.** `vm.rs` runs the program as written. Whatever the optimizer and the code generators do, results, messages and printed lines must stay the same. `ZURVAN_WITHOUT=inline,values,...` switches passes off one by one.
2. **A bug gets a test first**, in `tests/`, that fails without the fix.
3. **Libraries are written in Zurvan** (`crates/zurvan/src/lib/`). Rust is only for what the language cannot do itself.
4. **Messages are part of the language.** Say what is wrong, where, and how to fix it.
5. No generated code without a test that shows it is right.

## Reporting a problem

The smallest program that shows it, what you expected, what happened, and `zurvan version`. For security problems see [SECURITY.md](SECURITY.md).
