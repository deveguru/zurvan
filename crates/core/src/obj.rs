//! Objects: a count of owners, a kind, and the data. A value is 64 bits: a number, a small variant (odd), or the
//! address of an object (even, not zero).
use crate::heap::*;
use core::{slice, str};

pub const REC: u8 = 0; pub const LIST: u8 = 1; pub const STR: u8 = 2; pub const MAP: u8 = 3;
/// `rc`: owners. Below zero the object is never freed and never written, so all threads may share it (the texts of the
/// program). A count that runs over also ends there: that value is kept until the end of the task and stays correct.
/// `sub`: a list's element kind, a map's kind of key, whether a text is plain ASCII. `flag`: the elements are objects.
/// `n`: the number of fields. Records: `tag` is the variant or function, `mask` says which fields are objects.
#[repr(C)] pub struct Obj { pub rc: i32, pub kind: u8, pub sub: u8, pub flag: u8, pub n: u8, pub tag: u32, pub mask: u32 }
/// Lists and texts. `cap` 0 with a length: a text that lives right behind its own object.
#[repr(C)] pub struct Buf { _head: u64, pub ptr: *mut u8, pub len: u64, pub cap: u64 }
pub const O_TAG: usize = 8; pub const O_FIELDS: usize = 16; pub const O_PTR: usize = 8; pub const O_LEN: usize = 16; pub const O_CAP: usize = 24;
const TEXT: usize = 32;
/// Owners of a value that is never freed.
pub const FOREVER: i32 = i32::MIN;

/// Kinds of list elements by size in memory.
pub mod ek { pub const W8: u8 = 0; pub const U8: u8 = 1; pub const I8: u8 = 2; pub const U16: u8 = 3; pub const I16: u8 = 4; pub const U32: u8 = 5; pub const I32: u8 = 6; }
#[inline(always)] pub fn width(e: u8) -> usize { match e { ek::W8 => 8, ek::U8 | ek::I8 => 1, ek::U16 | ek::I16 => 2, _ => 4 } }
#[inline(always)] unsafe fn load(p: *const u8, i: usize, e: u8) -> u64 { unsafe { match e { ek::W8 => *(p as *const u64).add(i), ek::U8 => *p.add(i) as u64, ek::I8 => *(p as *const i8).add(i) as i64 as u64, ek::U16 => *(p as *const u16).add(i) as u64, ek::I16 => *(p as *const i16).add(i) as i64 as u64, ek::U32 => *(p as *const u32).add(i) as u64, _ => *(p as *const i32).add(i) as i64 as u64 } } }
#[inline(always)] unsafe fn store(p: *mut u8, i: usize, e: u8, v: u64) { unsafe { match width(e) { 8 => *(p as *mut u64).add(i) = v, 1 => *p.add(i) = v as u8, 2 => *(p as *mut u16).add(i) = v as u16, _ => *(p as *mut u32).add(i) = v as u32 } } }

#[inline(always)] pub fn heap(v: u64) -> bool { v & 1 == 0 && v != 0 }
#[inline(always)] pub fn obj<'a>(v: u64) -> &'a mut Obj { unsafe { &mut *(v as *mut Obj) } }
#[inline(always)] pub(crate) fn buf<'a>(v: u64) -> &'a mut Buf { unsafe { &mut *(v as *mut Buf) } }
#[inline(always)] pub fn dup(v: u64) -> u64 { if heap(v) { let x = obj(v); if x.rc > 0 { x.rc = x.rc.wrapping_add(1) } } v }
/// One owner less. True when none is left.
#[inline(always)] pub fn lose(v: u64) -> bool { let x = obj(v); debug_assert!(x.tag != 0xDDDDDDDD, "a value was used after it was freed"); if x.rc == 1 { return true } if x.rc > 0 { x.rc -= 1 } false }
pub fn tag(v: u64) -> u64 { if v & 1 == 1 { v >> 1 } else { obj(v).tag as u64 } }
pub fn fields<'a>(v: u64) -> &'a mut [u64] { unsafe { slice::from_raw_parts_mut((v as *mut u8).add(O_FIELDS) as *mut u64, obj(v).n as usize) } }
pub const fn rec_size(n: usize) -> usize { O_FIELDS + 8 * n + if n > 32 { 8 } else { 0 } }
/// Which fields are objects; with more than 32 fields the rest stands behind them.
pub fn rec_mask(v: u64) -> u64 { let x = obj(v); x.mask as u64 | if x.n > 32 { unsafe { *((v as *mut u8).add(O_FIELDS + 8 * x.n as usize) as *const u64) << 32 } } else { 0 } }
/// The first two words of a new record.
pub const fn rec_head(n: usize, tag: u32, mask: u64) -> (u64, u64) { (1 | (REC as u64) << 32 | (n as u64) << 56, tag as u64 | (mask & 0xFFFF_FFFF) << 32) }

pub fn len(v: u64) -> usize { buf(v).len as usize }
/// Elements of a list whose elements take the whole 64 bits.
pub fn items<'a>(v: u64) -> &'a [u64] { assert!(obj(v).sub == ek::W8); let x = buf(v); if x.len == 0 { &[] } else { unsafe { slice::from_raw_parts(x.ptr as *const u64, x.len as usize) } } }
/// Element `i`, which must exist.
#[inline] pub fn at(v: u64, i: usize) -> u64 { debug_assert!(i < len(v)); unsafe { load(buf(v).ptr, i, obj(v).sub) } }
#[inline] pub fn set_at(v: u64, i: usize, x: u64) { debug_assert!(i < len(v)); unsafe { store(buf(v).ptr, i, obj(v).sub, x) } }
/// How many elements fit into a list, and changing how many it has.
pub fn room(v: u64) -> u64 { buf(v).cap }
pub fn set_len(v: u64, n: u64) { buf(v).len = n }
/// Where the elements of a list are; they move when the list grows.
pub fn data(v: u64) -> u64 { buf(v).ptr as u64 }
/// Reads and writes element `i` behind such an address.
#[inline] pub fn peek(p: u64, i: u64, e: u8) -> u64 { unsafe { load(p as *const u8, i as usize, e) } }
#[inline] pub fn poke(p: u64, i: u64, e: u8, v: u64) { unsafe { store(p as *mut u8, i as usize, e, v) } }
pub fn elems(v: u64) -> impl ExactSizeIterator<Item = u64> + DoubleEndedIterator + Clone { (0..len(v)).map(move |i| at(v, i)) }
/// The bytes of a text, or of a list as they are in memory.
pub fn raw<'a>(v: u64) -> &'a [u8] { let x = buf(v); let n = x.len as usize * if obj(v).kind == LIST { width(obj(v).sub) } else { 1 }; if n == 0 { &[] } else { unsafe { slice::from_raw_parts(x.ptr, n) } } }
pub fn text<'a>(v: u64) -> &'a str { unsafe { str::from_utf8_unchecked(raw(v)) } }
/// All letters are one byte, so positions need no counting. The answer is remembered in the text.
pub fn ascii(v: u64) -> bool { let x = obj(v); if x.sub == 0 { let s = 2 - raw(v).is_ascii() as u8; if x.rc < 0 { return s == 1 } x.sub = s } x.sub == 1 }

/// Copies a few bytes without a call.
#[inline(always)] pub(crate) unsafe fn short_copy(s: *const u8, d: *mut u8, n: usize) {
    unsafe { macro_rules! ends { ($t:ty) => { { let (a, b) = ((s as *const $t).read_unaligned(), (s.add(n - size_of::<$t>()) as *const $t).read_unaligned()); (d as *mut $t).write_unaligned(a); (d.add(n - size_of::<$t>()) as *mut $t).write_unaligned(b) } } }
        if n > 16 { core::ptr::copy_nonoverlapping(s, d, n) } else if n >= 8 { ends!(u64) } else if n >= 4 { ends!(u32) } else if n >= 2 { ends!(u16) } else if n == 1 { *d = *s } }
}
/// The same bytes; short ones are compared without a call.
#[inline(always)] pub(crate) fn alike(a: &[u8], b: &[u8]) -> bool {
    let n = a.len(); if n != b.len() { return false } let (x, y) = (a.as_ptr(), b.as_ptr());
    unsafe { macro_rules! ends { ($t:ty) => { { let k = n - size_of::<$t>(); (x as *const $t).read_unaligned() == (y as *const $t).read_unaligned() && (x.add(k) as *const $t).read_unaligned() == (y.add(k) as *const $t).read_unaligned() } } }
        if n > 16 { a == b } else if n >= 8 { ends!(u64) } else if n >= 4 { ends!(u32) } else if n >= 2 { ends!(u16) } else { n == 0 || *x == *y } }
}
/// Whether freeing it can free something else.
pub(crate) fn has_kids(v: u64) -> bool { let x = obj(v); match x.kind { REC => x.mask != 0 || x.n > 32, STR => false, MAP => x.flag != 0 || x.sub != 0, _ => x.flag != 0 } }
/// The fields and elements that are plain numbers.
pub fn plain_kids(v: u64, mut f: impl FnMut(u64)) { let x = obj(v); match x.kind { REC => { let m = rec_mask(v); for (i, x) in fields(v).iter().enumerate() { if m >> i & 1 == 0 { f(*x) } } } _ => {} } }
pub fn is_text(v: u64) -> bool { obj(v).kind == STR }
pub fn each_kid(v: u64, mut f: impl FnMut(u64)) {
    let x = obj(v);
    match x.kind {
        REC => { let mut m = rec_mask(v); let fs = fields(v); while m != 0 { f(fs[m.trailing_zeros() as usize]); m &= m - 1 } }
        LIST => if x.flag != 0 { items(v).iter().for_each(|c| f(*c)) }
        MAP => for (k, c) in crate::map::pairs(v) { if x.sub != 0 { f(k) } if x.flag != 0 { f(c) } }
        _ => {}
    }
}

impl Heap {
    #[inline] pub fn rec(&mut self, tag: u32, mask: u64, f: &[u64]) -> u64 {
        assert!(f.len() <= 64); let p = self.alloc(rec_size(f.len())); let (a, b) = rec_head(f.len(), tag, mask);
        unsafe { *(p as *mut u64) = a; *(p as *mut u64).add(1) = b; core::ptr::copy_nonoverlapping(f.as_ptr(), (p as *mut u64).add(2), f.len()); if f.len() > 32 { *(p as *mut u64).add(2 + f.len()) = mask >> 32 } } p as u64
    }
    fn head(&mut self, size: usize, kind: u8, sub: u8, flag: u8) -> u64 { let p = self.alloc(size); unsafe { *(p as *mut u64) = 1 | (kind as u64) << 32 | (sub as u64) << 40 | (flag as u64) << 48 } p as u64 }

    // ---- lists
    /// An empty list with room for `cap` elements.
    pub fn list(&mut self, e: u8, refs: bool, cap: usize) -> u64 { let v = self.head(32, LIST, e, refs as u8); let x = buf(v); x.ptr = core::ptr::null_mut(); x.len = 0; x.cap = 0; if cap > 0 { self.reserve(v, cap) } v }
    pub fn list_of(&mut self, e: u8, refs: bool, l: &[u64]) -> u64 { let v = self.list(e, refs, l.len()); let x = buf(v); for (i, y) in l.iter().enumerate() { unsafe { store(x.ptr, i, e, *y) } } x.len = l.len() as u64; v }
    /// A list from the bytes of its elements.
    pub fn list_raw(&mut self, e: u8, refs: bool, b: &[u8]) -> u64 { let n = b.len() / width(e); let v = self.list(e, refs, n); let x = buf(v); unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), x.ptr, b.len()) } x.len = n as u64; v }
    /// Room for `n` elements in all; exactly what is asked for when the list is new, more when it grows.
    pub fn reserve(&mut self, v: u64, n: usize) {
        let x = buf(v); let w = if obj(v).kind == LIST { width(obj(v).sub) } else { 1 }; if n <= x.cap as usize { return }
        let have = x.cap as usize * w; let Some(want) = n.checked_mul(w).filter(|b| *b < isize::MAX as usize / 2) else { panic!("a list is too large for this machine") };
        let more = if have == 0 { want } else if have < 1 << 16 { have * 2 } else if have < 16 << 20 { have + have / 2 } else { have + have / 4 }; let size = Heap::room(want.max(more).max(16)); let size = size - size % w;
        x.ptr = if have == 0 { self.alloc(size) } else { unsafe { self.resize(x.ptr, have, size) } }; x.cap = (size / w) as u64
    }
    #[inline] pub fn push(&mut self, v: u64, y: u64) { let x = buf(v); if x.len == x.cap { self.reserve(v, x.len as usize + 1) } unsafe { store(x.ptr, x.len as usize, obj(v).sub, y) } x.len += 1 }
    /// Adds the same element, a number, `n` times.
    pub fn fill(&mut self, v: u64, y: u64, n: usize) { let x = buf(v); let m = x.len as usize; self.reserve(v, m + n); let e = obj(v).sub; unsafe { match width(e) { 1 => core::ptr::write_bytes(x.ptr.add(m), y as u8, n), 8 => core::slice::from_raw_parts_mut((x.ptr as *mut u64).add(m), n).fill(y), _ => for i in m..m + n { store(x.ptr, i, e, y) } } } x.len = (m + n) as u64 }
    pub fn pop(&mut self, v: u64) -> Option<u64> { let x = buf(v); if x.len == 0 { return None } let y = at(v, x.len as usize - 1); x.len -= 1; Some(y) }
    pub fn insert(&mut self, v: u64, i: usize, y: u64) { let x = buf(v); let n = x.len as usize; assert!(i <= n); self.reserve_one(v); let w = width(obj(v).sub); unsafe { let p = x.ptr.add(i * w); core::ptr::copy(p, p.add(w), (n - i) * w); store(x.ptr, i, obj(v).sub, y) } x.len += 1 }
    fn reserve_one(&mut self, v: u64) { let x = buf(v); if x.len == x.cap { self.reserve(v, x.len as usize + 1) } }
    pub fn remove(&mut self, v: u64, i: usize) -> u64 { let x = buf(v); let n = x.len as usize; assert!(i < n); let y = at(v, i); let w = width(obj(v).sub); unsafe { let p = x.ptr.add(i * w); core::ptr::copy(p.add(w), p, (n - i - 1) * w) } x.len -= 1; y }
    /// Empties a list and frees its elements.
    pub fn empty(&mut self, v: u64) { let x = buf(v); let n = core::mem::take(&mut x.len) as usize; if obj(v).flag != 0 { for i in 0..n { self.release(unsafe { *(x.ptr as *const u64).add(i) }) } } }
    /// Elements `a..b` as a new list; objects get another owner.
    pub fn slice(&mut self, v: u64, a: usize, b: usize) -> u64 { let (e, r) = (obj(v).sub, obj(v).flag != 0); let w = width(e); let n = self.list_raw(e, r, &raw(v)[a * w..b * w]); if r { items(n).iter().for_each(|x| { dup(*x); }) } n }
    /// Adds the elements of `b`, which may be the same list.
    pub fn append(&mut self, v: u64, b: u64) { let (n, m) = (len(v), len(b)); self.reserve(v, n + m); let w = width(obj(v).sub); if obj(v).flag != 0 { items(b)[..m].iter().for_each(|x| { dup(*x); }) } unsafe { core::ptr::copy_nonoverlapping(buf(b).ptr, buf(v).ptr.add(n * w), m * w) } buf(v).len = (n + m) as u64 }
    pub fn reverse(&mut self, v: u64) { let n = len(v); for i in 0..n / 2 { let (a, b) = (at(v, i), at(v, n - 1 - i)); set_at(v, i, b); set_at(v, n - 1 - i, a) } }

    // ---- texts
    /// A new text of `n` bytes that lives behind its own object, and where its bytes go; nothing when it is too long for that.
    #[inline(always)] pub(crate) fn room_for_text(&mut self, n: usize) -> Option<(u64, *mut u8)> { if TEXT + n > SMALL { return None } let v = self.head(TEXT + n, STR, 0, 0); let x = buf(v); let to = (v as *mut u8).wrapping_add(TEXT); x.ptr = to; x.len = n as u64; x.cap = 0; Some((v, to)) }
    pub fn str(&mut self, s: &str) -> u64 { self.bytes(s.as_bytes()) }
    /// Text, or the inside of a `Bytes`; only `Bytes` may hold something that is not text.
    pub fn bytes(&mut self, s: &[u8]) -> u64 {
        let own = TEXT + s.len() <= SMALL; let v = self.head(if own { TEXT + s.len() } else { TEXT }, STR, 0, 0); let x = buf(v); x.len = s.len() as u64; x.cap = 0;
        if own { x.ptr = (v as *mut u8).wrapping_add(TEXT) } else { let n = Heap::room(s.len()); x.ptr = self.alloc(n); x.cap = n as u64 }
        unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), x.ptr, s.len()) } v
    }
    /// Adds to a text that has one owner. `s` must not be a part of it.
    pub fn push_str(&mut self, v: u64, s: &[u8]) {
        let x = buf(v); let n = x.len as usize; let all = n + s.len(); if s.is_empty() { return }
        if x.cap == 0 { if TEXT + all > Heap::block(v) { let size = Heap::room((all * 2).max(64)); let p = self.alloc(size); unsafe { core::ptr::copy_nonoverlapping(x.ptr, p, n) } x.ptr = p; x.cap = size as u64 } } else if all > x.cap as usize { self.reserve(v, all) }
        unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), x.ptr.add(n), s.len()) } x.len = all as u64;
        let o = obj(v); if o.sub == 1 && !s.is_ascii() { o.sub = 2 }
    }

    /// A value nobody else holds: the same one, or a copy of the top level.
    #[inline] pub fn uniq(&mut self, v: u64) -> u64 { if !heap(v) || obj(v).rc == 1 { v } else { self.copy(v) } }
    #[cold] pub fn copy(&mut self, v: u64) -> u64 {
        let x = obj(v); let n = match x.kind {
            REC => { let m = rec_mask(v); let n = self.rec(x.tag, m, fields(v)); each_kid(n, |c| { dup(c); }); n }
            LIST => self.slice(v, 0, len(v)), STR => { let n = self.bytes(raw(v)); obj(n).sub = x.sub; n } _ => crate::map::copy(self, v) };
        lose(v); n
    }
}

/// Texts of a program: made once, shared by all tasks, freed with the program.
pub struct Fixed { pub all: alloc::vec::Vec<u64>, heap: Heap }
unsafe impl Sync for Fixed {} unsafe impl Send for Fixed {}
impl Fixed { pub fn new<'a>(s: impl Iterator<Item = &'a str>) -> Fixed { let mut heap = Heap::new((0, 0)); let all = s.map(|s| { let v = heap.str(s); ascii(v); obj(v).rc = FOREVER; v }).collect(); Fixed { all, heap } } pub fn held(&self) -> usize { self.heap.held() } }
