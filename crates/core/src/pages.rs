//! Where the pages of all tasks come from. An allocator asked for one aligned page sets aside two and touches both, which
//! doubles what a waiting task costs. So pages are cut from larger pieces; a piece goes back when all its pages are free.
use crate::heap::PAGE;
use alloc::{alloc::{alloc, dealloc, handle_alloc_error}, boxed::Box};
use core::{alloc::Layout, cell::UnsafeCell, ptr::null_mut, sync::atomic::{AtomicBool, Ordering::*}};

/// Pages in one piece.
const MANY: usize = if cfg!(target_arch = "wasm32") { 8 } else { 64 };
const PIECE: Layout = match Layout::from_size_align(PAGE * MANY, PAGE) { Ok(l) => l, Err(_) => panic!() };
pub struct Piece { at: *mut u8, free: *mut u8, used: usize, fresh: usize, prev: *mut Piece, next: *mut Piece }
/// The pieces that have a free page.
struct Pool { shut: AtomicBool, list: UnsafeCell<*mut Piece> }
unsafe impl Sync for Pool {}
static POOL: Pool = Pool { shut: AtomicBool::new(false), list: UnsafeCell::new(null_mut()) };
impl Pool {
    /// The work inside is a few instructions long and never asks the system for anything.
    fn with<T>(&self, f: impl FnOnce(&mut *mut Piece) -> T) -> T {
        while self.shut.compare_exchange_weak(false, true, Acquire, Relaxed).is_err() { core::hint::spin_loop() }
        let r = f(unsafe { &mut *self.list.get() }); self.shut.store(false, Release); r
    }
}
unsafe fn link(l: &mut *mut Piece, s: *mut Piece) { unsafe { (*s).prev = null_mut(); (*s).next = *l; if !l.is_null() { (**l).prev = s } *l = s } }
unsafe fn unlink(l: &mut *mut Piece, s: *mut Piece) { unsafe { let (a, b) = ((*s).prev, (*s).next); if a.is_null() { *l = b } else { (*a).next = b } if !b.is_null() { (*b).prev = a } } }
unsafe fn cut(l: &mut *mut Piece) -> Option<(*mut u8, *mut Piece)> {
    let s = *l; if s.is_null() { return None }
    unsafe {
        let p = if !(*s).free.is_null() { let p = (*s).free; (*s).free = *(p as *mut *mut u8); p } else { let p = (*s).at.add((*s).fresh * PAGE); (*s).fresh += 1; p };
        (*s).used += 1; if (*s).free.is_null() && (*s).fresh == MANY { unlink(l, s) } Some((p, s))
    }
}
/// A page, and the piece it must be given back with.
pub fn take() -> (*mut u8, *mut Piece) {
    if let Some(r) = POOL.with(|l| unsafe { cut(l) }) { return r }
    let at = unsafe { alloc(PIECE) }; if at.is_null() { handle_alloc_error(PIECE) }
    let s = Box::into_raw(Box::new(Piece { at, free: null_mut(), used: 0, fresh: 0, prev: null_mut(), next: null_mut() }));
    POOL.with(|l| unsafe { link(l, s); cut(l).unwrap() })
}
/// # Safety
/// `p` and `s` came from `take` together, and nobody uses the page any more.
pub unsafe fn give(p: *mut u8, s: *mut Piece) {
    let empty = POOL.with(|l| unsafe {
        if (*s).free.is_null() && (*s).fresh == MANY { link(l, s) }
        *(p as *mut *mut u8) = (*s).free; (*s).free = p; (*s).used -= 1;
        // one empty piece stays, so that a program at the edge does not ask again and again
        let e = (*s).used == 0 && !((*s).prev.is_null() && (*s).next.is_null()); if e { unlink(l, s) } e
    });
    if empty { unsafe { dealloc((*s).at, PIECE); drop(Box::from_raw(s)) } }
}
