//! Maps that keep their order. The pairs stand one after the other; up to eight are simply looked through, more get an
//! index. Hashes start from secret numbers. If somebody still finds keys that collide, the map notices the long search
//! and changes to SipHash, which nobody can aim at without the key.
use crate::{heap::*, obj::*};
use core::hash::Hasher;

#[repr(C)] pub(crate) struct Tab { _head: u64, pairs: *mut [u64; 2], /** for every place of the index: where the pair is (4 bytes), and behind all of them one byte that says what the place holds */ slots: *mut u8, gone: *mut u64, len: u32, live: u32, cap: u32, mask: u32, sip: u32, /** where the last key was found: `m[k] = (m.get(k) ?? 0) + 1` looks twice for the same one */ last: core::cell::Cell<u32> }
const FEW: u32 = 8; const LONG: usize = 24;
/// What the byte of a place says: seven bits of the hash, nobody yet, or somebody who left.
const FREE: u8 = 0x80; const LEFT: u8 = 0xFE;
/// Bytes of an index with `n` places; the first eight bytes stand at the end once more, so that eight can be read anywhere.
fn size_of_index(n: usize) -> usize { n * 5 + 8 }
fn tab<'a>(v: u64) -> &'a mut Tab { unsafe { &mut *(v as *mut Tab) } }
pub fn map_len(v: u64) -> usize { tab(v).live as usize }
#[cfg(test)] pub(crate) fn uses_sip(v: u64) -> bool { tab(v).sip != 0 }
fn is_gone(t: &Tab, i: usize) -> bool { !t.gone.is_null() && unsafe { *t.gone.add(i / 64) >> (i % 64) & 1 == 1 } }
/// Keys and values in the order in which the keys came.
pub fn pairs(v: u64) -> impl Iterator<Item = (u64, u64)> + Clone { let t = tab(v); let (p, n) = (t.pairs, t.len as usize); (0..n).filter(move |i| !is_gone(tab(v), *i)).map(move |i| unsafe { let [k, x] = *p.add(i); (k, x) }) }
/// A key while it is looked for: a number, or text that need not be an object.
#[derive(Clone, Copy)] pub enum Key<'a> { I(u64), S(&'a [u8]) }
/// The key inside a value: `v` is a number or a text object, as the map `m` has them.
pub fn key<'a>(m: u64, v: u64) -> Key<'a> { if obj(m).sub != 0 { Key::S(raw(v)) } else { Key::I(v) } }

fn fold(a: u64, b: u64) -> u64 { let r = a as u128 * b as u128; r as u64 ^ (r >> 64) as u64 }
const P: u64 = 0x9E37_79B9_7F4A_7C15; const Q: u64 = 0xA076_1D64_78BD_642F;
fn word(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }
pub(crate) fn hash_of(k: Key, seed: (u64, u64), sip: bool) -> u32 {
    if sip { let mut h = siphasher::sip::SipHasher13::new_with_keys(seed.0, seed.1); match k { Key::I(n) => h.write_u64(n), Key::S(s) => h.write(s) } let r = h.finish(); return (r >> 32) as u32 ^ r as u32 }
    let r = match k {
        // twice: after one round, keys at equal distances still land close together
        Key::I(n) => fold(fold(n ^ seed.0, seed.1 | 1) ^ seed.1, Q),
        Key::S(s) => {
            let n = s.len(); let mut h = seed.0; let mut i = 0; while n - i > 16 { h = fold(word(s, i) ^ h, word(s, i + 8) ^ seed.1); i += 16 }
            let (a, b) = if n >= 16 { (word(s, n - 16), word(s, n - 8)) } else if n >= 8 { (word(s, 0), word(s, n - 8)) } else if n >= 4 { (u32::from_le_bytes(s[..4].try_into().unwrap()) as u64, u32::from_le_bytes(s[n - 4..].try_into().unwrap()) as u64) } else if n > 0 { ((s[0] as u64) << 16 | (s[n / 2] as u64) << 8 | s[n - 1] as u64, 0) } else { (0, 0) };
            fold(fold(a ^ h ^ P, b ^ seed.1), Q ^ n as u64)
        }
    };
    (r >> 32) as u32 ^ r as u32
}
#[inline(always)] fn same(k: Key, have: u64) -> bool { match k { Key::I(n) => n == have, Key::S(s) => alike(raw(have), s) } }

/// Eight places are looked at together. Bits of the bytes that may be `t`; the key itself is compared afterwards.
#[inline(always)] fn like(g: u64, t: u8) -> u64 { let x = g ^ (t as u64).wrapping_mul(0x0101_0101_0101_0101); x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080 }
/// Bits of the bytes that are free: only they have the highest bit and not the one below it.
#[inline(always)] fn free(g: u64) -> u64 { g & !(g << 1) & 0x8080_8080_8080_8080 }
impl Tab {
    #[inline(always)] unsafe fn bytes(&self) -> *mut u8 { unsafe { self.slots.add((self.mask as usize + 1) * 4) } }
    #[inline(always)] unsafe fn group(&self, s: usize) -> u64 { unsafe { u64::from_le((self.bytes().add(s) as *const u64).read_unaligned()) } }
    #[inline(always)] unsafe fn pos(&self, s: usize) -> *mut u32 { unsafe { (self.slots as *mut u32).add(s) } }
    unsafe fn mark(&mut self, s: usize, b: u8) { unsafe { *self.bytes().add(s) = b; if s < 8 { *self.bytes().add(self.mask as usize + 1 + s) = b } } }
}
#[inline(always)] unsafe fn seek(t: &Tab, k: Key, h: u32) -> Option<(usize, usize)> {
    unsafe { let mask = t.mask as usize; let mut s = h as usize & mask; let mut step = 0; loop {
        let g = t.group(s); let mut m = like(g, (h >> 25) as u8); while m != 0 { let at = (s + m.trailing_zeros() as usize / 8) & mask; let i = *t.pos(at) as usize; if same(k, (*t.pairs.add(i))[0]) { return Some((at, i)) } m &= m - 1 }
        if free(g) != 0 { return None } step += 8; s = (s + step) & mask } }
}
/// Puts a new position into the index and says how far it had to go.
unsafe fn place(t: &mut Tab, h: u32, i: usize) -> usize { unsafe { let mask = t.mask as usize; let mut s = h as usize & mask; let (mut step, mut far) = (0, 0); loop { let m = t.group(s) & 0x8080_8080_8080_8080; if m != 0 { let at = (s + m.trailing_zeros() as usize / 8) & mask; *t.pos(at) = i as u32; t.mark(at, (h >> 25) as u8); return far } far += 1; step += 8; s = (s + step) & mask } } }

pub(crate) fn free_tables(h: &mut Heap, v: u64) { let t = tab(v); unsafe { if t.cap > 0 { h.free(t.pairs as *mut u8, t.cap as usize * 16) } if t.mask > 0 { h.free(t.slots, size_of_index(t.mask as usize + 1)) } if !t.gone.is_null() { h.free(t.gone as *mut u8, (t.cap as usize).div_ceil(64) * 8) } } }
pub(crate) fn copy(h: &mut Heap, v: u64) -> u64 {
    let (n, t) = (h.map(obj(v).sub != 0, obj(v).flag != 0, map_len(v)), tab(v)); let (s, r) = (obj(v).sub != 0, obj(v).flag != 0); tab(n).sip = t.sip; let m = tab(n);
    for (i, (k, x)) in pairs(v).enumerate() { if s { dup(k); } if r { dup(x); } unsafe { *m.pairs.add(i) = [k, x] } } m.len = t.live; m.live = t.live;
    if m.mask > 0 { if t.mask == m.mask && t.gone.is_null() { unsafe { core::ptr::copy_nonoverlapping(t.slots, m.slots, size_of_index(m.mask as usize + 1)) } } else { h.index(n) } } n
}

impl Heap {
    /// An empty map with room for `cap` keys.
    pub fn map(&mut self, str_key: bool, refs: bool, cap: usize) -> u64 { let p = self.alloc(size_of::<Tab>()); let head = 1 | (MAP as u64) << 32 | (str_key as u64) << 40 | (refs as u64) << 48; unsafe { *(p as *mut Tab) = Tab { _head: head, pairs: core::ptr::null_mut(), slots: core::ptr::null_mut(), gone: core::ptr::null_mut(), len: 0, live: 0, cap: 0, mask: 0, sip: 0, last: core::cell::Cell::new(0) } } if cap > 0 { self.grow(p as u64, cap) } p as u64 }
    /// Makes the pairs dense, with room for `n`, and builds the index.
    fn grow(&mut self, v: u64, n: usize) {
        let t = tab(v); assert!(n < 1 << 30, "a map is too large"); let size = Heap::room(n.max(4) * 16); let cap = size / 16;
        unsafe {
            if t.gone.is_null() && t.cap > 0 { t.pairs = self.resize(t.pairs as *mut u8, t.cap as usize * 16, cap * 16) as *mut [u64; 2] }
            else { let p = self.alloc(cap * 16) as *mut [u64; 2]; let mut i = 0; for (k, x) in pairs(v) { *p.add(i) = [k, x]; i += 1 } if t.cap > 0 { self.free(t.pairs as *mut u8, t.cap as usize * 16) } if !t.gone.is_null() { self.free(t.gone as *mut u8, (t.cap as usize).div_ceil(64) * 8); t.gone = core::ptr::null_mut() } t.pairs = p; t.len = t.live }
        }
        t.cap = cap as u32; if cap as u32 > FEW { let m = (cap + cap / 7 + 1).next_power_of_two().max(16); if t.mask as usize + 1 != m { if t.mask > 0 { unsafe { self.free(t.slots, size_of_index(t.mask as usize + 1)) } } t.slots = self.alloc(size_of_index(m)); t.mask = m as u32 - 1 } self.index(v) } else if t.mask > 0 { unsafe { self.free(t.slots, size_of_index(t.mask as usize + 1)) } t.slots = core::ptr::null_mut(); t.mask = 0 }
    }
    fn index(&mut self, v: u64) {
        let t = tab(v); loop {
            unsafe { core::ptr::write_bytes(t.bytes(), FREE, t.mask as usize + 9) } let mut far = 0;
            for i in 0..t.len as usize { let k = key(v, unsafe { (*t.pairs.add(i))[0] }); let h = hash_of(k, self.seed, t.sip != 0); far = far.max(unsafe { place(t, h, i) }) }
            if far <= LONG || t.sip != 0 { return } t.sip = 1
        }
    }
    fn find(&self, v: u64, k: Key) -> Option<(usize, usize)> {
        let t = tab(v); if t.mask == 0 { return (0..t.len as usize).find(|i| !is_gone(t, *i) && same(k, unsafe { (*t.pairs.add(*i))[0] })).map(|i| (0, i)) }
        let r = unsafe { seek(t, k, hash_of(k, self.seed, t.sip != 0)) }; if let Some((_, i)) = r { t.last.set(i as u32) } r
    }
    pub fn map_get(&self, v: u64, k: Key) -> Option<u64> { self.find(v, k).map(|(_, i)| unsafe { (*tab(v).pairs.add(i))[1] }) }
    /// Sets a value and gives back the old one. `new` makes the key when it is not there yet; the map then owns it.
    pub fn map_put_with(&mut self, v: u64, k: Key, x: u64, new: impl FnOnce(&mut Heap) -> u64) -> Option<u64> {
        let t = tab(v); if t.mask > 0 { let i = t.last.get() as usize; if i < t.len as usize && !is_gone(t, i) && same(k, unsafe { (*t.pairs.add(i))[0] }) { return Some(core::mem::replace(unsafe { &mut (*t.pairs.add(i))[1] }, x)) } }
        let h = if t.mask > 0 { hash_of(k, self.seed, t.sip != 0) } else { 0 };
        let hit = if t.mask > 0 { unsafe { seek(t, k, h) } } else { self.find(v, k) };
        if let Some((_, i)) = hit { return Some(core::mem::replace(unsafe { &mut (*t.pairs.add(i))[1] }, x)) }
        let kv = new(self); let full = t.len == t.cap; if full { let n = t.live as usize; self.grow(v, if n < 4 { 4 } else { n * 2 }) }
        let i = t.len as usize; unsafe { *t.pairs.add(i) = [kv, x] } t.len += 1; t.live += 1;
        if t.mask > 0 { let h = if full { hash_of(key(v, kv), self.seed, t.sip != 0) } else { h }; if unsafe { place(t, h, i) } > LONG && t.sip == 0 { t.sip = 1; self.index(v) } } None
    }
    /// `m[k] = (m.get(k) ?? d) + x` with whole numbers, looking only once. False when the sum does not fit.
    pub fn map_add(&mut self, v: u64, k: u64, d: i64, x: i64) -> bool {
        let key = key(v, k); if let Some((_, i)) = self.find(v, key) { let p = unsafe { &mut (*tab(v).pairs.add(i))[1] }; let Some(n) = (*p as i64).checked_add(x) else { return false }; *p = n as u64; return true }
        let Some(n) = d.checked_add(x) else { return false }; self.map_put(v, k, n as u64); true
    }
    /// Adds `x` to the number of a text key that is already there, given by its bytes: `None` when the key is not there.
    pub fn map_add_bytes(&mut self, v: u64, b: &[u8], x: i64) -> Option<bool> {
        let (_, i) = self.find(v, Key::S(b))?; let p = unsafe { &mut (*tab(v).pairs.add(i))[1] }; let Some(n) = (*p as i64).checked_add(x) else { return Some(false) }; *p = n as u64; Some(true)
    }
    /// The same with a key that is a value; the map takes its own share of it.
    pub fn map_put(&mut self, v: u64, k: u64, x: u64) -> Option<u64> { let s = obj(v).sub != 0; self.map_put_with(v, key(v, k), x, |_| if s { dup(k) } else { k }) }
    pub fn map_remove(&mut self, v: u64, k: Key) -> Option<u64> {
        let (s, i) = self.find(v, k)?; let t = tab(v);
        unsafe {
            let [kv, x] = *t.pairs.add(i);
            // whoever was put behind it is still looked for beyond this place
            if t.mask > 0 { t.mark(s, LEFT) }
            t.live -= 1;
            if i as u32 + 1 == t.len { t.len -= 1 } else {
                if t.gone.is_null() { let n = (t.cap as usize).div_ceil(64); t.gone = self.alloc(n * 8) as *mut u64; core::ptr::write_bytes(t.gone, 0, n) } *t.gone.add(i / 64) |= 1 << (i % 64);
                if t.len > 16 && t.live < t.len / 2 { self.grow(v, t.live as usize) }
            }
            if obj(v).sub != 0 { self.release(kv) } Some(x)
        }
    }
}
