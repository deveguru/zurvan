//! Memory of one task. Small blocks live in pages of one size, big ones stand alone; ending the task gives everything
//! back at once, in whatever state the program stopped. An empty page goes back while the program still runs.
use crate::{obj::*, pages::{self, Piece}};
use alloc::{alloc::{alloc, dealloc, handle_alloc_error, realloc}, vec::Vec};
use core::{alloc::Layout, ptr::null_mut};

/// Size and alignment of a page: from any block its page is found by clearing the low bits.
pub const PAGE: usize = 8192;
/// Blocks up to this size come from pages.
pub const SMALL: usize = 1024;
/// Sizes 8 to 128 in steps of 8, then four steps for every doubling.
pub const CLASSES: usize = 29;
const HEAD: usize = 64;
const KEEP: usize = 8;
const SIZES: [u16; CLASSES] = { let mut s = [8u16; CLASSES]; let mut i = 1; while i < 17 { s[i] = 8 * i as u16; i += 1 } let (mut base, mut i) = (128u16, 17); while i < CLASSES { let mut k = 1; while k <= 4 { s[i] = base + base / 4 * k; i += 1; k += 1 } base *= 2 } s };
pub const fn class(size: usize) -> usize {
    if size <= 128 { return if size == 0 { 1 } else { size.div_ceil(8) } }
    let up = usize::BITS - 1 - (size - 1).leading_zeros(); // 7 for 129..=256
    17 + (up as usize - 7) * 4 + ((size - 1) >> (up - 2) & 3)
}

#[repr(C)] pub struct Page { pub free: *mut u8, pub used: u32, class: u16, state: u16, fresh: usize, next: *mut Page, prev: *mut Page, all_next: *mut Page, all_prev: *mut Page, from: *mut Piece }
/// Where a page is: the one that gives memory now, full, or waiting in the list of its size.
const NOW: u16 = 0; const FULL: u16 = 1; const WAIT: u16 = 2;
struct Never(Page);
unsafe impl Sync for Never {}
/// Stands for "no page yet", so that taking a block needs only one test.
static NONE: Never = Never(Page { free: null_mut(), used: 0, class: 0, state: FULL, fresh: PAGE, next: null_mut(), prev: null_mut(), all_next: null_mut(), all_prev: null_mut(), from: null_mut() });
#[repr(C)] struct Big { prev: *mut Big, next: *mut Big, size: usize, _pad: usize }
const BIG: usize = size_of::<Big>();

#[repr(C)] pub struct Heap {
    /// The page that gives blocks of each size; machine code reads this.
    pub now: [*mut Page; CLASSES],
    wait: [*mut Page; CLASSES], all: *mut Page, big: *mut Big, bigs: usize, spare: Vec<*mut Page>, todo: Vec<u64>,
    /// Secret numbers for the hashes of this task's maps.
    pub seed: (u64, u64),
}
fn big_layout(size: usize) -> Layout { match Layout::from_size_align(size + BIG, 16) { Ok(l) => l, Err(_) => panic!("a value is too large for this machine") } }
/// The page of a small block.
#[inline(always)] fn page_of(p: *mut u8) -> *mut Page { p.map_addr(|a| a & !(PAGE - 1)) as *mut Page }

impl Heap {
    pub fn new(seed: (u64, u64)) -> Heap { let none = &raw const NONE.0 as *mut Page; Heap { now: [none; CLASSES], wait: [null_mut(); CLASSES], all: null_mut(), big: null_mut(), bigs: 0, spare: Vec::new(), todo: Vec::new(), seed } }

    /// Memory for `size` bytes, aligned to 8. The same `size` must be given back to `free`.
    #[inline] pub fn alloc(&mut self, size: usize) -> *mut u8 {
        if size > SMALL { return self.alloc_big(size) }
        unsafe { let c = class(size); let p = self.now[c]; let b = (*p).free; if b.is_null() { return self.more(c) } (*p).free = *(b as *mut *mut u8); (*p).used += 1; b }
    }
    #[cold] #[inline(never)] fn more(&mut self, c: usize) -> *mut u8 {
        unsafe {
            let mut p = self.now[c];
            if (*p).fresh + SIZES[c] as usize > PAGE {
                if (*p).class != 0 { (*p).state = FULL }
                p = self.wait[c];
                if p.is_null() { p = self.page(c) } else { self.unwait(p) }
                (*p).state = NOW; self.now[c] = p;
            }
            if (*p).free.is_null() {
                // make a few blocks at a time: memory that is never used is never touched
                let size = SIZES[c] as usize; let n = ((PAGE - (*p).fresh) / size).min(32); let first = (p as *mut u8).add((*p).fresh);
                for i in 0..n { let b = first.add(i * size); *(b as *mut *mut u8) = if i + 1 < n { b.add(size) } else { null_mut() } }
                (*p).free = first; (*p).fresh += n * size;
            }
            let b = (*p).free; (*p).free = *(b as *mut *mut u8); (*p).used += 1; b
        }
    }
    unsafe fn page(&mut self, c: usize) -> *mut Page {
        unsafe {
            let (p, from) = match self.spare.pop() { Some(p) => (p, (*p).from), None => { let (p, s) = pages::take(); (p as *mut Page, s) } };
            *p = Page { free: null_mut(), used: 0, class: c as u16, state: NOW, fresh: HEAD, next: null_mut(), prev: null_mut(), all_next: self.all, all_prev: null_mut(), from };
            if !self.all.is_null() { (*self.all).all_prev = p } self.all = p; p
        }
    }
    unsafe fn unwait(&mut self, p: *mut Page) { unsafe { let (a, b) = ((*p).prev, (*p).next); if a.is_null() { self.wait[(*p).class as usize] = b } else { (*a).next = b } if !b.is_null() { (*b).prev = a } (*p).prev = null_mut(); (*p).next = null_mut() } }
    pub unsafe fn free(&mut self, b: *mut u8, size: usize) { if size > SMALL { return unsafe { self.free_big(b) } } unsafe { self.free_small(b) } }
    #[inline] unsafe fn free_small(&mut self, b: *mut u8) {
        unsafe {
            let p = page_of(b); #[cfg(debug_assertions)] core::ptr::write_bytes(b, 0xDD, SIZES[(*p).class as usize] as usize);
            *(b as *mut *mut u8) = (*p).free; (*p).free = b; (*p).used -= 1;
            if (*p).state != NOW { self.gave(p) }
        }
    }
    /// A block came back to a page that is not in use right now.
    unsafe fn gave(&mut self, p: *mut Page) {
        unsafe {
            if (*p).used == 0 {
                if (*p).state == WAIT { self.unwait(p) } let (a, b) = ((*p).all_prev, (*p).all_next); if a.is_null() { self.all = b } else { (*a).all_next = b } if !b.is_null() { (*b).all_prev = a } self.drop_page(p)
            } else if (*p).state == FULL { let c = (*p).class as usize; (*p).state = WAIT; (*p).prev = null_mut(); (*p).next = self.wait[c]; if !self.wait[c].is_null() { (*self.wait[c]).prev = p } self.wait[c] = p }
        }
    }
    unsafe fn drop_page(&mut self, p: *mut Page) { if self.spare.len() < KEEP { self.spare.push(p) } else { unsafe { pages::give(p as *mut u8, (*p).from) } } }

    fn alloc_big(&mut self, size: usize) -> *mut u8 { unsafe { let l = big_layout(size); let b = alloc(l) as *mut Big; if b.is_null() { handle_alloc_error(l) } self.bigs += 1; self.link(b, size) } }
    unsafe fn link(&mut self, b: *mut Big, size: usize) -> *mut u8 { unsafe { *b = Big { prev: null_mut(), next: self.big, size, _pad: 0 }; if !self.big.is_null() { (*self.big).prev = b } self.big = b; (b as *mut u8).add(BIG) } }
    unsafe fn unlink(&mut self, p: *mut u8) -> (*mut Big, usize) { unsafe { let b = p.sub(BIG) as *mut Big; let x = &*b; if x.prev.is_null() { self.big = x.next } else { (*x.prev).next = x.next } if !x.next.is_null() { (*x.next).prev = x.prev } (b, x.size) } }
    unsafe fn free_big(&mut self, p: *mut u8) { unsafe { let (b, size) = self.unlink(p); self.bigs -= 1; dealloc(b as *mut u8, big_layout(size)) } }
    /// Changes the size of a block, keeping what both sizes hold.
    pub unsafe fn resize(&mut self, p: *mut u8, old: usize, new: usize) -> *mut u8 {
        unsafe {
            if old > SMALL && new > SMALL { let (b, size) = self.unlink(p); let l = big_layout(new); let n = realloc(b as *mut u8, big_layout(size), l.size()) as *mut Big; if n.is_null() { handle_alloc_error(l) } return self.link(n, new) }
            let n = self.alloc(new); core::ptr::copy_nonoverlapping(p, n, old.min(new)); self.free(p, old); n
        }
    }
    /// What a block of at least `size` bytes really offers.
    pub fn room(size: usize) -> usize { if size > SMALL { size.next_multiple_of(16) } else { SIZES[class(size)] as usize } }
    /// Room in the block of an object, from its page.
    pub fn block(v: u64) -> usize { unsafe { SIZES[(*page_of(v as *mut u8)).class as usize] as usize } }

    /// Frees everything, whatever state the program stopped in.
    pub fn clear(&mut self) {
        unsafe {
            let mut p = self.all; while !p.is_null() { let n = (*p).all_next; self.drop_page(p); p = n }
            let mut b = self.big; while !b.is_null() { let n = (*b).next; dealloc(b as *mut u8, big_layout((*b).size)); b = n }
        }
        self.all = null_mut(); self.big = null_mut(); self.bigs = 0; self.now = [&raw const NONE.0 as *mut Page; CLASSES]; self.wait = [null_mut(); CLASSES]; self.todo.clear();
    }
    /// Blocks in use. Nothing is counted while the program runs; this walks over the pages.
    pub fn live(&self) -> i64 { let mut n = self.bigs as i64; let mut p = self.all; while !p.is_null() { unsafe { n += (*p).used as i64; p = (*p).all_next } } n }
    /// Bytes taken from outside.
    pub fn held(&self) -> usize { let mut n = self.spare.len() * PAGE; let mut p = self.all; while !p.is_null() { unsafe { n += PAGE; p = (*p).all_next } } let mut b = self.big; while !b.is_null() { unsafe { n += (*b).size + BIG; b = (*b).next } } n }

    /// One owner less; the last one frees the value and everything only it held.
    #[inline] pub fn release(&mut self, v: u64) { if heap(v) && lose(v) { self.end(v) } }
    /// Frees a value that has no owner left.
    pub fn end(&mut self, v: u64) {
        if obj(v).kind == STR && buf(v).cap == 0 { return unsafe { self.free_small(v as *mut u8) } }
        if !has_kids(v) { return self.free_one(v) }
        // a work list instead of recursion: long chains must not use up the stack
        let base = self.todo.len(); self.todo.push(v);
        while self.todo.len() > base {
            let v = self.todo.pop().unwrap(); let todo = &mut self.todo; each_kid(v, |c| if heap(c) && lose(c) { todo.push(c) }); self.free_one(v)
        }
    }
    fn free_one(&mut self, v: u64) {
        unsafe {
            match obj(v).kind {
                LIST => { let x = buf(v); if x.cap != 0 { self.free(x.ptr, x.cap as usize * width(obj(v).sub)) } }
                STR => { let x = buf(v); if x.cap != 0 { self.free(x.ptr, x.cap as usize) } }
                MAP => crate::map::free_tables(self, v), _ => {}
            }
            self.free_small(v as *mut u8)
        }
    }
}
impl Drop for Heap { fn drop(&mut self) { self.clear(); for p in self.spare.drain(..) { unsafe { pages::give(p as *mut u8, (*p).from) } } } }
