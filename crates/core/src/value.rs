//! What the types of a program look like while it runs, and what every value can do: be shown, compared and ordered.
use crate::{heap::*, map::*, obj::*};
use alloc::{string::String, vec::Vec};
use core::{cell::Cell, cmp::Ordering, fmt::Write as _, str};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub enum IK { I8, I16, I32, I64, U8, U16, U32, U64 }
impl IK {
    pub const ALL: [(IK, &'static str); 8] = [(IK::I8, "i8"), (IK::I16, "i16"), (IK::I32, "i32"), (IK::I64, "i64"), (IK::U8, "u8"), (IK::U16, "u16"), (IK::U32, "u32"), (IK::U64, "u64")];
    pub fn name(self) -> &'static str { Self::ALL.iter().find(|x| x.0 == self).unwrap().1 }
    pub fn range(self) -> (i128, i128) {
        match self { IK::I8 => (-128, 127), IK::I16 => (-32768, 32767), IK::I32 => (i32::MIN as _, i32::MAX as _), IK::I64 => (i64::MIN as _, i64::MAX as _), IK::U8 => (0, 255), IK::U16 => (0, 65535), IK::U32 => (0, u32::MAX as _), IK::U64 => (0, u64::MAX as _) }
    }
    pub fn wide(self, bits: i64) -> i128 { if self == IK::U64 { bits as u64 as i128 } else { bits as i128 } }
    pub fn fits(self, v: i128) -> bool { let (a, b) = self.range(); a <= v && v <= b }
    pub fn bits(self) -> u32 { match self { IK::I8 | IK::U8 => 8, IK::I16 | IK::U16 => 16, IK::I32 | IK::U32 => 32, _ => 64 } }
    pub fn signed(self) -> bool { matches!(self, IK::I8 | IK::I16 | IK::I32 | IK::I64) }
    /// Keeps the low bits, as the machine does.
    pub fn wrap(self, v: u64) -> u64 { match self { IK::I8 => v as i8 as i64 as u64, IK::I16 => v as i16 as i64 as u64, IK::I32 => v as i32 as i64 as u64, IK::U8 => v as u8 as u64, IK::U16 => v as u16 as u64, IK::U32 => v as u32 as u64, _ => v } }
    /// How a list keeps it.
    pub fn elem(self) -> u8 { match self { IK::I8 => ek::I8, IK::I16 => ek::I16, IK::I32 => ek::I32, IK::U8 => ek::U8, IK::U16 => ek::U16, IK::U32 => ek::U32, _ => ek::W8 } }
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum RT { Unit, Bool, Int(IK), F64, Str, List(u32), Map(u32, u32), Adt { name: String, st: bool, vars: Vec<(String, Vec<(String, u32)>)> }, Fn }
impl RT {
    pub fn is_ref(&self) -> bool { matches!(self, RT::Str | RT::List(_) | RT::Map(..) | RT::Adt { .. } | RT::Fn) }
    pub fn elem(&self) -> u8 { match self { RT::Bool => ek::U8, RT::Int(k) => k.elem(), _ => ek::W8 } }
}

/// Roughly where the stack of this thread is now.
#[inline(never)] pub fn here() -> u64 { let x = 0u8; core::hint::black_box(&x) as *const u8 as u64 }
/// Looks at values: the types of the program and how much stack may be used.
pub struct View<'a> { pub types: &'a [RT], pub heap: &'a Heap, pub limit: u64, pub deep: &'a Cell<bool> }
impl View<'_> {
    fn low(&self) -> bool { let l = here() < self.limit; if l { self.deep.set(true) } l }
    pub fn show(&self, s: &mut String, v: u64, t: u32, top: bool) {
        if self.low() { return }
        match &self.types[t as usize] {
            RT::Unit => s.push_str("()"), RT::Bool => s.push_str(if v != 0 { "true" } else { "false" }), RT::Int(IK::U64) => { let _ = write!(s, "{v}"); } RT::Int(_) => digits(s, v as i64), RT::F64 => { let _ = write!(s, "{:?}", f64::from_bits(v)); }
            RT::Str => if top { s.push_str(text(v)) } else { let _ = write!(s, "{:?}", text(v)); }, RT::Fn => s.push_str("fn"),
            RT::List(e) => { s.push('['); for (i, x) in elems(v).enumerate() { if i > 0 { s.push_str(", ") } self.show(s, x, *e, false) } s.push(']') }
            RT::Map(k, e) => { s.push('['); if map_len(v) == 0 { s.push(':') } for (i, (n, x)) in pairs(v).enumerate() { if i > 0 { s.push_str(", ") } if matches!(self.types[*k as usize], RT::Str) { let _ = write!(s, "{:?}", text(n)); } else { digits(s, n as i64) } s.push_str(": "); self.show(s, x, *e, false) } s.push(']') }
            RT::Adt { name, st, vars } => {
                if name == "Bytes" { let _ = write!(s, "Bytes({})", raw(fields(v)[0]).len()); return }
                if top && name == "Error" { return self.show(s, fields(v)[0], vars[0].1[0].1, true) }
                let (n, fs) = &vars[tag(v) as usize]; s.push_str(if *st { name } else { n }); if fs.is_empty() { if *st { s.push_str(" {}") } return }
                s.push_str(if *st { " { " } else { "(" }); for (i, (f, t)) in fs.iter().enumerate() { if i > 0 { s.push_str(", ") } if *st { let _ = write!(s, "{f}: "); } self.show(s, fields(v)[i], *t, false) } s.push_str(if *st { " }" } else { ")" })
            }
        }
    }
    pub fn eq(&self, a: u64, b: u64, t: u32) -> bool {
        if self.low() { return false }
        match &self.types[t as usize] {
            RT::F64 => f64::from_bits(a) == f64::from_bits(b), RT::Str => a == b || raw(a) == raw(b),
            RT::List(e) => match self.types[*e as usize] { RT::Bool | RT::Int(_) => raw(a) == raw(b), _ => len(a) == len(b) && items(a).iter().zip(items(b)).all(|(x, y)| self.eq(*x, *y, *e)) },
            RT::Map(_, e) => map_len(a) == map_len(b) && pairs(a).all(|(k, x)| self.heap.map_get(b, key(b, k)).is_some_and(|y| self.eq(x, y, *e))),
            RT::Adt { vars, .. } => tag(a) == tag(b) && vars[tag(a) as usize].1.iter().enumerate().all(|(i, (_, t))| self.eq(fields(a)[i], fields(b)[i], *t)),
            _ => a == b,
        }
    }
    pub fn order(&self, a: u64, b: u64, t: u32) -> Ordering { match &self.types[t as usize] { RT::Str => text(a).cmp(text(b)), RT::F64 => f64::from_bits(a).total_cmp(&f64::from_bits(b)), RT::Int(k) => k.wide(a as i64).cmp(&k.wide(b as i64)), _ => a.cmp(&b) } }
}
/// Whole numbers as text without the general formatting machinery.
pub fn digits(s: &mut String, v: i64) { let mut b = [0u8; 20]; let n = v.unsigned_abs(); let w = wide(n); unsafe { put_digits(b.as_mut_ptr().add(w), n) } if v < 0 { s.push('-') } s.push_str(str::from_utf8(&b[..w]).unwrap()) }

const PAIRS: &[u8; 200] = b"00010203040506070809101112131415161718192021222324252627282930313233343536373839404142434445464748495051525354555657585960616263646566676869707172737475767778798081828384858687888990919293949596979899";
/// How many digits a number has.
#[inline(always)] fn wide(n: u64) -> usize { const TEN: [u64; 20] = { let mut t = [0; 20]; let mut i = 1; let mut p = 1u64; while i < 20 { p *= 10; t[i] = p; i += 1 } t }; let g = ((64 - (n | 1).leading_zeros()) * 1233 >> 12) as usize; g + (n >= TEN[g]) as usize + (n == 0 && g > 0) as usize }
/// Writes the digits of a number so that they end before `end`.
#[inline(always)] unsafe fn put_digits(mut end: *mut u8, mut n: u64) { unsafe { while n >= 100 { let r = (n % 100) as usize; n /= 100; end = end.sub(2); core::ptr::copy_nonoverlapping(PAIRS.as_ptr().add(2 * r), end, 2) } if n >= 10 { core::ptr::copy_nonoverlapping(PAIRS.as_ptr().add(2 * n as usize), end.sub(2), 2) } else { *end.sub(1) = b'0' + n as u8 } } }
/// Up to 16 bytes as a number.
#[inline(always)] fn few(b: &[u8]) -> u128 { let n = b.len(); let p = b.as_ptr(); unsafe { if n >= 8 { let lo = (p as *const u64).read_unaligned() as u128; if n == 8 { return lo } let hi = (p.add(n - 8) as *const u64).read_unaligned() as u128; lo | hi >> (8 * (16 - n)) << 64 } else if n >= 4 { let lo = (p as *const u32).read_unaligned() as u64; let hi = (p.add(n - 4) as *const u32).read_unaligned() as u64; (lo | hi << (8 * (n - 4))) as u128 } else if n > 0 { (*p as u64 | (*p.add(n / 2) as u64) << (8 * (n / 2)) | (*p.add(n - 1) as u64) << (8 * (n - 1))) as u128 } else { 0 } } }
/// The digits of a number below 100,000,000, the first one lowest, and how many they are.
#[inline(always)] fn eight(v: u32) -> (u64, usize) {
    let two = |n: u32| u16::from_le_bytes([PAIRS[2 * n as usize], PAIRS[2 * n as usize + 1]]) as u64; let four = |n: u32| two(n / 100) | two(n % 100) << 16; let w = wide(v as u64);
    if v < 10_000 { (four(v) >> (8 * (4 - w)), w) } else { ((four(v / 10_000) | four(v % 10_000) << 32) >> (8 * (8 - w)), w) }
}
impl Heap {
    /// Text from pieces (value and type one after the other) when all of them are texts and whole numbers: straight into its place.
    /// `m[text] = (m.get(text) ?? d) + x` where the text is put together from `a` as `join` does: a short text that is a key
    /// already is only looked up, so nothing is made or given back. `None` when a part is no text or whole number.
    pub fn map_add_join(&mut self, types: &[RT], m: u64, d: i64, x: i64, a: &[u64]) -> Option<bool> {
        let mut buf = [0u8; 64]; let mut n = 0usize; let mut short = true;
        for p in a.chunks_exact(2) {
            match &types[p[1] as usize] {
                RT::Str => { let b = raw(p[0]); if n + b.len() > buf.len() { short = false; break } buf[n..n + b.len()].copy_from_slice(b); n += b.len() }
                RT::Int(k) => { let (v, minus) = if *k == IK::U64 { (p[0], false) } else { ((p[0] as i64).unsigned_abs(), (p[0] as i64) < 0) }; if n + 21 > buf.len() { short = false; break } if minus { buf[n] = b'-'; n += 1 } let w = wide(v); unsafe { put_digits(buf.as_mut_ptr().add(n + w), v) }; n += w }
                _ => return None,
            }
        }
        if short { if let Some(ok) = self.map_add_bytes(m, &buf[..n], x) { return Some(ok) } }
        let k = self.join(types, a)?; let r = self.map_add(m, k, d, x); self.release(k); Some(r)
    }
    pub fn join(&mut self, types: &[RT], a: &[u64]) -> Option<u64> {
        let one = |p: &[u64]| -> Option<(u64, bool, bool)> { Some(match &types[p[1] as usize] { RT::Str => (p[0], false, true), RT::Int(IK::U64) => (p[0], false, false), RT::Int(_) => ((p[0] as i64).unsigned_abs(), (p[0] as i64) < 0, false), _ => return None }) };
        // a short one is put together in a register and written once: it is mostly read right away, for looking something up,
        // and a processor waits when it reads a word that was just written in pieces
        let (mut acc, mut n) = (0u128, 0usize);
        for p in a.chunks_exact(2) {
            let (v, minus, s) = one(p)?; if s { let b = raw(v); if n + b.len() > 16 { n = 99; break } acc |= few(b) << (8 * n as u32 & 127); n += b.len(); continue }
            if v >= 100_000_000 || n > 7 { n = 99; break } if minus { acc |= (b'-' as u128) << (8 * n); n += 1 } let (bits, w) = eight(v as u32); acc |= (bits as u128) << (8 * n); n += w
        }
        if n <= 16 { let (v, to) = self.room_for_text(n)?; unsafe { if n > 0 { (to as *mut u64).write_unaligned(acc as u64) } if n > 8 { (to.add(8) as *mut u64).write_unaligned((acc >> 64) as u64) } } return Some(v) }
        let mut n = 0; for p in a.chunks_exact(2) { let (v, minus, s) = one(p)?; n += if s { len(v) } else { wide(v) + minus as usize } }
        let (v, mut to) = self.room_for_text(n)?;
        for p in a.chunks_exact(2) { let (x, minus, s) = one(p)?; unsafe { if s { let b = raw(x); short_copy(b.as_ptr(), to, b.len()); to = to.add(b.len()) } else { if minus { *to = b'-'; to = to.add(1) } to = to.add(wide(x)); put_digits(to, x) } } }
        Some(v)
    }
}
