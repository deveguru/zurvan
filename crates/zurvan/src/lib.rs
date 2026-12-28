//! Zurvan: the language, its two engines and its runtime.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::not_unsafe_ptr_arg_deref, clippy::missing_transmute_annotations)]
// what a program needs while it runs, also in a browser
pub mod ast; pub mod diag; pub mod host; pub mod ir; pub mod native; pub mod rt; pub mod testing; pub mod types; pub mod vm; pub mod wait;
#[cfg(target_arch = "wasm32")] pub mod web;
// the compiler, and what needs a whole computer
#[cfg(not(target_arch = "wasm32"))] pub mod cgi;
#[cfg(not(target_arch = "wasm32"))] pub mod check;
#[cfg(not(target_arch = "wasm32"))] pub mod deploy;
#[cfg(not(target_arch = "wasm32"))] pub mod exec;
#[cfg(not(target_arch = "wasm32"))] pub mod expand;
#[cfg(not(target_arch = "wasm32"))] pub mod fmt;
#[cfg(not(target_arch = "wasm32"))] pub mod image;
#[cfg(not(target_arch = "wasm32"))] pub mod lex;
#[cfg(not(target_arch = "wasm32"))] pub mod lower;
#[cfg(not(target_arch = "wasm32"))] pub mod opt;
#[cfg(not(target_arch = "wasm32"))] pub mod os;
#[cfg(not(target_arch = "wasm32"))] pub mod page;
#[cfg(not(target_arch = "wasm32"))] pub mod parse;
#[cfg(not(target_arch = "wasm32"))] pub mod run;
#[cfg(not(target_arch = "wasm32"))] pub mod sched;
#[cfg(not(target_arch = "wasm32"))] pub mod stacks;
#[cfg(not(target_arch = "wasm32"))] pub mod svc;
#[cfg(not(target_arch = "wasm32"))] pub mod live;
#[cfg(not(target_arch = "wasm32"))] pub mod task;
#[cfg(not(target_arch = "wasm32"))] pub mod update;
#[cfg(not(target_arch = "wasm32"))] pub mod wasm;
#[cfg(not(target_arch = "wasm32"))] pub mod x64;
