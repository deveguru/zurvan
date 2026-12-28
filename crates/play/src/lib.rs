//! The compiler as a WebAssembly module: a page turns text into a program without any server.
#![cfg(target_arch = "wasm32")]
#![allow(static_mut_refs)]
use zurvan::{fmt, front};
static mut OUT: [Vec<u8>; 2] = [Vec::new(), Vec::new()];
#[unsafe(no_mangle)] pub extern "C" fn p_alloc(n: usize) -> *mut u8 { Box::into_raw(vec![0u8; n.max(1)].into_boxed_slice()) as *mut u8 }
unsafe fn taken(p: *mut u8, n: usize) -> String { let mut v = unsafe { Vec::from_raw_parts(p, n.max(1), n.max(1)) }; v.truncate(n); String::from_utf8_lossy(&v).into_owned() }
/// The code (0) or the text (1) of the last answer.
#[unsafe(no_mangle)] pub extern "C" fn p_out(i: usize) -> *const u8 { unsafe { OUT[i].as_ptr() } }
#[unsafe(no_mangle)] pub extern "C" fn p_len(i: usize) -> usize { unsafe { OUT[i].len() } }
fn put(code: Vec<u8>, text: String) { unsafe { OUT = [code, text.into_bytes()] } }
/// 1: a program, its code and its head. 0: a list of mistakes, as people read them.
#[unsafe(no_mangle)] pub extern "C" fn p_compile(p: *mut u8, n: usize, tests: u32) -> u32 {
    // a mistake of the compiler itself is told to the page
    std::panic::set_hook(Box::new(|i| put(vec![], i.to_string()))); let src = unsafe { taken(p, n) };
    match front::compile(vec![("main.zur".into(), src)]) {
        Err((f, e)) => { put(vec![], e.iter().map(|d| f.show(d)).collect::<Vec<_>>().join("\n")); 0 }
        Ok(mut p) => { if tests == 0 { p.tests.clear() } match front::pack(p) { Ok((c, h, _)) => { put(c, h); 1 } Err(m) => { put(vec![], m); 0 } } }
    }
}
