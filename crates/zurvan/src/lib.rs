//! Zurvan: the language, its two engines and its runtime.
#![allow(clippy::too_many_arguments, clippy::type_complexity, clippy::not_unsafe_ptr_arg_deref, clippy::missing_transmute_annotations)]
pub mod ast; pub mod cgi; pub mod check; pub mod deploy; pub mod diag; pub mod exec; pub mod expand; pub mod fmt; pub mod image; pub mod ir; pub mod lex; pub mod lower; pub mod native; pub mod opt; pub mod os; pub mod parse; pub mod rt; pub mod run; pub mod svc; pub mod task; pub mod types; pub mod update; pub mod vm; pub mod x64;
