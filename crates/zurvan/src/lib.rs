//! Zurvan: the language, its two engines and its runtime.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::not_unsafe_ptr_arg_deref, clippy::missing_transmute_annotations)]
// what a program needs while it runs, also in a browser
extern crate alloc;
pub mod ast; pub mod diag; pub mod host; pub mod ir; pub mod native; pub mod parquet; pub mod spm; pub mod tensor;
pub mod gpu; pub mod rt; pub mod testing; pub mod types; pub mod vm; pub mod wait;
#[cfg(target_arch = "wasm32")] pub mod web;
// the compiler; it also runs in a page
pub mod check; pub mod expand; pub mod fmt; pub mod front; pub mod lex; pub mod lower; pub mod opt; mod pairs; pub mod pack; pub mod parse; pub mod wasm;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod webapi;
// what needs a whole computer
#[cfg(not(target_arch = "wasm32"))] pub mod cgi;
#[cfg(not(target_arch = "wasm32"))] pub mod memory;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod deploy;
#[cfg(not(target_arch = "wasm32"))] pub mod exec;
#[cfg(not(target_arch = "wasm32"))] pub mod image;
#[cfg(not(target_arch = "wasm32"))] pub mod os;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod page;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod project;
#[cfg(all(feature = "full", feature = "patterns", not(target_arch = "wasm32")))] pub mod npm;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod mcp;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod start;
#[cfg(not(target_arch = "wasm32"))] pub mod hardware;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod service;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod jail;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod gate;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod chain;
#[cfg(not(target_arch = "wasm32"))] pub mod run;
#[cfg(not(target_arch = "wasm32"))] pub mod sched;
#[cfg(not(target_arch = "wasm32"))] pub mod stacks;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod svc;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod net;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod live;
#[cfg(not(target_arch = "wasm32"))] pub mod task;
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub mod update;
#[cfg(not(target_arch = "wasm32"))] pub mod engine;
#[cfg(not(target_arch = "wasm32"))] pub mod x64;
