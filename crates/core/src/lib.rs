//! The small core of the Zurvan runtime: memory, text, lists, maps and how values are shown and compared.
//! It needs no operating system. Memory comes from outside through Rust's global allocator, so the same code
//! runs in a normal program, in WebAssembly and in a kernel.
#![no_std]
#![allow(clippy::missing_safety_doc, clippy::not_unsafe_ptr_arg_deref, clippy::too_many_arguments)]
extern crate alloc;
pub mod heap; mod pages;
pub mod map;
pub mod obj;
pub mod parcel;
pub mod value;
pub use heap::*;
pub use map::*;
pub use obj::*;
pub use parcel::*;
pub use value::*;
#[cfg(test)] mod tests;
