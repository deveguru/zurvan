//! What is built in and needs no operating system. The full runtime and the smallest one (`crates/micro`) share this file: each
//! brings its own `Ctx`, with the fields that are used here.
use super::{Ctx, F, NK};
use alloc::{format, string::String, vec, vec::Vec};
use zurvan_core::*;
pub fn out_of_range(c: &mut Ctx, i: u64, n: usize) -> u64 { c.fail(format!("position {} is outside the list, it has {n} element(s)", i as i64)) }
pub fn overflow(k: IK) -> String { format!("the result does not fit in {}", k.name()) }
pub fn conv(f: NK, t: NK, v: u64) -> Result<u64, String> {
    match (f, t) {
        (NK::F, NK::F) => Ok(v), (NK::I(k), NK::F) => Ok((k.wide(v as i64) as f64).to_bits()),
        (NK::I(k), NK::I(t)) => { let x = k.wide(v as i64); if t.fits(x) { Ok(x as u64) } else { Err(format!("{x} does not fit in {}", t.name())) } }
        (NK::F, NK::I(t)) => { let x = f64::from_bits(v); if x.abs() < 1e30 && t.fits(x as i128) { Ok(x as i128 as u64) } else { Err(format!("{x:?} does not fit in {}", t.name())) } }
    }
}
pub(super) fn f(v: u64) -> f64 { f64::from_bits(v) }
/// The byte where letter `n` starts.
fn ch_at(v: u64, n: i64) -> usize { let s = text(v); if n <= 0 { 0 } else if ascii(v) { (n as usize).min(s.len()) } else { s.char_indices().nth(n as usize).map_or(s.len(), |x| x.0) } }
fn inside(c: &mut Ctx, l: u64, i: u64, extra: usize) -> Option<usize> { let len = len(l); if (i as i64) < 0 || i as usize >= len + extra { c.fail(format!("position {} is outside the list, it has {len} element(s)", i as i64)); None } else { Some(i as usize) } }
/// Text from pieces, and counting in a map: machine code calls these two without looking them up in the table.
pub fn concat(c: &mut Ctx, a: &[u64]) -> u64 { let t = &c.prog().types; if let Some(v) = c.h.join(t, a) { return v } let mut s = core::mem::take(&mut c.scratch); s.clear(); for p in a.chunks(2) { c.show(&mut s, p[0], p[1] as u32, true) } let r = c.str(&s); if s.len() <= 1 << 16 { c.scratch = s } r }
pub fn map_add(c: &mut Ctx, a: &[u64]) -> u64 { if c.h.map_add(a[0], a[1], a[2] as i64, a[3] as i64) { 0 } else { c.fail(overflow(IK::I64)) } }
impl Ctx {
    /// True when a value is nested so deeply that following it would use up the stack.
    pub fn low(&self) -> bool { let l = here() < self.deepest_native(); if l { self.deep.set(true) } l }
    pub fn ty(&self, i: u64) -> &'static RT { &self.prog().types[i as usize] }
    pub fn fail(&mut self, m: impl Into<String>) -> u64 { if self.trap == 0 { self.trap = 1; self.msg = m.into(); } 0 }
    pub fn place(&self) -> &str { self.prog().sites.get(self.site as usize).map_or("", |s| s) }
    // ---- values
    pub fn rec(&mut self, tag: u32, mask: u64, f: &[u64]) -> u64 { self.h.rec(tag, mask, f) }
    pub fn str(&mut self, s: &str) -> u64 { self.h.str(s) }
    /// Text or the inside of a `Bytes`; only `Bytes` may hold something that is not text.
    pub fn bytes(&mut self, s: &[u8]) -> u64 { self.h.bytes(s) }
    /// A list of values that take 64 bits each: objects, `i64`, `f64`.
    pub fn list(&mut self, refs: bool, l: Vec<u64>) -> u64 { self.h.list_of(ek::W8, refs, &l) }
    /// A list whose elements have the type `t`.
    pub fn typed(&mut self, t: u64, l: &[u64]) -> u64 { let t = self.ty(t); self.h.list_of(t.elem(), t.is_ref(), l) }
    pub fn release(&mut self, v: u64) { self.h.release(v) }
    pub(super) fn view(&self) -> View<'_> { View { types: &self.prog().types, heap: &self.h, limit: self.deepest_native(), deep: &self.deep } }
    pub fn show(&self, s: &mut String, v: u64, t: u32, top: bool) { self.view().show(s, v, t, top) }
    pub fn eq(&self, a: u64, b: u64, t: u32) -> bool { self.view().eq(a, b, t) }
    pub(super) fn order(&self, a: u64, b: u64, t: u64) -> core::cmp::Ordering { self.view().order(a, b, t as u32) }
    pub fn some(&mut self, v: u64, r: bool) -> u64 { self.rec(1, r as u64, &[v]) }
    pub fn ok(&mut self, v: u64, r: bool) -> u64 { self.rec(0, r as u64, &[v]) }
    pub fn bad(&mut self, m: String) -> u64 { let s = self.str(&m); let e = self.rec(0, 1, &[s]); self.rec(1, 1, &[e]) }
    pub fn res<T>(&mut self, r: Result<T, String>, f: impl FnOnce(&mut Ctx, T) -> (u64, bool)) -> u64 { match r { Ok(v) => { let (v, r) = f(self, v); self.ok(v, r) } Err(e) => self.bad(e) } }
    pub(super) fn strs(&mut self, v: impl Iterator<Item = String>) -> u64 { let l = v.map(|s| self.str(&s)).collect(); self.list(true, l) }
    pub(super) fn parts<'a>(&mut self, v: impl Iterator<Item = &'a str>) -> u64 { let l = v.map(|s| self.str(s)).collect(); self.list(true, l) }
    pub(super) fn prov_order(&mut self, n: usize) -> Vec<usize> { self.prov_stack.split_off(self.prov_stack.len() - n) }
}
pub const PURE: &[(&str, F)] = &[
    ("%provide", |c, a| { if c.prov.is_empty() { c.prov = vec![vec![]; c.prog().ops.len()] } for p in a.chunks(2) { c.prov[p[0] as usize].push(p[1]); c.prov_stack.push(p[0] as usize) } 0 }),
    ("%unprovide", |c, a| { // the newest `provide` block: its operations are the ones on top
        let n = a[0] as usize; let ops = c.prov_order(n); for o in ops { let v = c.prov[o].pop().unwrap(); c.release(v) } 0 }),
    ("%limit", |c, a| { c.limits.push(a[0] as u32); 0 }), ("%unlimit", |c, _| { c.limits.pop(); 0 }),
    // while a provided function works it is out of the way: when it asks the same service, it means the one outside of it
    ("%service", |c, a| match c.prov.get(a[0] as usize).and_then(|p| p.last()) { Some(1) => { let n = &c.prog().ops[a[0] as usize]; c.fail(format!("`{n}` was used, but this `provide` does not define it")) } Some(_) => c.prov[a[0] as usize].pop().unwrap(), None => 0 }),
    ("%back", |c, a| { c.prov[a[0] as usize].push(a[1]); 0 }),
    ("%missing", |c, a| { let n = &c.prog().ops[a[0] as usize]; c.fail(format!("nothing provides `{n}` here")) }),
    ("%concat", concat),
    ("%list", |c, a| c.h.list_of((a[0] >> 1) as u8, a[0] & 1 != 0, &a[1..])),
    ("%map", |c, a| { let (s, r) = (matches!(c.ty(a[0]), RT::Str), c.ty(a[1]).is_ref()); let m = c.h.map(s, r, a.len() / 2 - 1); for p in a[2..].chunks(2) { if let Some(old) = c.h.map_put(m, p[0], p[1]) { if r { c.release(old) } } if s { c.release(p[0]) } } m }),
    ("%map_at", |c, a| match c.h.map_get(a[0], key(a[0], a[1])) { Some(v) => v, None => { let mut t = String::new(); c.show(&mut t, a[1], a[2] as u32, false); c.fail(format!("the map has no key {t}")) } }),
    ("%map_raw", |c, a| { c.h.map_put(a[0], a[1], a[2]); 0 }),
    ("%map_set", |c, a| { if let Some(old) = c.h.map_put(a[0], a[1], a[2]) { if obj(a[0]).flag != 0 { c.release(old) } } 0 }),
    // a loop that only adds the same number: all turns but the last at once; gives the counter from which the loop goes on
    ("%fill", |c, a| { let n = (a[3] as i64).saturating_sub(a[2] as i64).saturating_sub(1); if n < 8 || n > 1 << 30 { return a[2] } c.h.fill(a[0], a[1], n as usize); a[3] - 1 }),
    ("%map_add", map_add),
    // the same, with a key put together from parts as `%concat` does: [map, default, number, parts...]
    ("%map_add_join", |c, a| { let t = &c.prog().types; match c.h.map_add_join(t, a[0], a[1] as i64, a[2] as i64, &a[3..]) { Some(true) => 0, Some(false) => c.fail(overflow(IK::I64)), None => { let k = concat(c, &a[3..]); let r = map_add(c, &[a[0], k, a[1], a[2]]); c.release(k); r } } }),
    ("%assert", |c, a| if a.is_empty() { c.fail("assert failed") } else { let (mut x, mut y) = (String::new(), String::new()); c.show(&mut x, a[1], a[3] as u32, false); c.show(&mut y, a[2], a[3] as u32, false); let op = ["+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">="][a[0] as usize]; c.fail(format!("assert failed: {x} {op} {y}")) }),
    ("%eq", |c, a| c.eq(a[0], a[1], a[2] as u32) as u64),
    ("%frem", |_, a| (f(a[0]) % f(a[1])).to_bits()),
    ("%cmp", |_, a| text(a[0]).cmp(text(a[1])) as i64 as u64),
    ("print", |c, a| { let mut s = String::new(); c.show(&mut s, a[0], a[1] as u32, true); s.push('\n'); c.write(&s); 0 }),
    ("panic", |c, a| c.fail(text(a[0]))),
    ("assume", |c, a| if a[0] == 0 { c.fail("%assume") } else { 0 }),
    ("abs", |c, a| match c.ty(a[1]) { RT::F64 => f(a[0]).abs().to_bits(), RT::Int(k) => { let v = k.wide(a[0] as i64).abs(); if k.fits(v) { v as u64 } else { c.fail(format!("{v} does not fit in {}", k.name())) } } _ => 0 }),
    ("zero", |_, _| 0),
    #[cfg(not(feature = "lite"))] ("div_ceil", |c, a| { let RT::Int(k) = c.ty(a[2]) else { return 0 }; let (x, y) = (k.wide(a[0] as i64), k.wide(a[1] as i64)); if y == 0 { return c.fail("division by zero") } let q = x.div_euclid(y); let r = if x.rem_euclid(y) != 0 && y > 0 { q + 1 } else if y < 0 { -(x.div_euclid(-y)) } else { q }; r as i64 as u64 }),
    ("shift_left", |c, a| { let RT::Int(k) = c.ty(a[2]) else { return 0 }; if a[1] >= 64 { return c.fail("shift by 64 or more") } let v = k.wide(a[0] as i64) << a[1]; if k.fits(v) { v as u64 } else { c.fail(format!("the result does not fit in {}", k.name())) } }),
    ("shift_right", |c, a| { let RT::Int(k) = c.ty(a[2]) else { return 0 }; if a[1] >= 64 { return c.fail("shift by 64 or more") } (k.wide(a[0] as i64) >> a[1]) as u64 }),
    ("f64.is_nan", |_, a| f(a[0]).is_nan() as u64),
    ("str.len", |_, a| if ascii(a[0]) { len(a[0]) as u64 } else { text(a[0]).chars().count() as u64 }), ("str.bytes", |_, a| text(a[0]).len() as u64),
    ("str.push", |c, a| { c.h.push_str(a[0], raw(a[1])); 0 }),
    ("str.slice", |c, a| { let s = text(a[0]); let (x, y) = (ch_at(a[0], a[1] as i64), ch_at(a[0], a[2] as i64)); c.str(if x < y { &s[x..y] } else { "" }) }),
    ("str.chars", |c, a| c.parts(text(a[0]).split_inclusive(|_| true))), ("str.lines", |c, a| c.parts(text(a[0]).lines())),
    #[cfg(not(feature = "lite"))] ("str.words", |c, a| c.parts(text(a[0]).split_whitespace())),
    #[cfg(not(feature = "lite"))] ("str.split", |c, a| if text(a[1]).is_empty() { c.parts(text(a[0]).split_inclusive(|_| true)) } else { c.parts(text(a[0]).split(text(a[1]))) }),
    #[cfg(not(feature = "lite"))] ("str.trim", |c, a| c.str(text(a[0]).trim())),
    #[cfg(not(feature = "lite"))] ("str.upper", |c, a| c.str(&text(a[0]).to_uppercase())),
    #[cfg(not(feature = "lite"))] ("str.lower", |c, a| c.str(&text(a[0]).to_lowercase())),
    #[cfg(not(feature = "lite"))] ("str.replace", |c, a| c.str(&text(a[0]).replace(text(a[1]), text(a[2])))),
    #[cfg(not(feature = "lite"))] ("str.repeat", |c, a| if a[1] as i64 > 0 && (text(a[0]).len() as u128 * a[1] as u128) > 1 << 32 { c.fail("the text would be too long") } else { c.str(&text(a[0]).repeat((a[1] as i64).max(0) as usize)) }),
    #[cfg(not(feature = "lite"))] ("str.contains", |_, a| text(a[0]).contains(text(a[1])) as u64),
    ("str.starts_with", |_, a| text(a[0]).starts_with(text(a[1])) as u64), ("str.ends_with", |_, a| text(a[0]).ends_with(text(a[1])) as u64),
    #[cfg(not(feature = "lite"))] ("str.find", |c, a| match text(a[0]).find(text(a[1])) { Some(i) => { let n = text(a[0])[..i].chars().count() as u64; c.some(n, false) } None => 1 }),
    ("str.to_i64", |c, a| match text(a[0]).trim().parse::<i64>() { Ok(v) => c.some(v as u64, false), Err(_) => 1 }),
    #[cfg(not(feature = "lite"))] ("str.to_f64", |c, a| match text(a[0]).trim().parse::<f64>() { Ok(v) => c.some(v.to_bits(), false), Err(_) => 1 }),
    ("str.join", |c, a| { let v: Vec<&str> = items(a[1]).iter().map(|x| text(*x)).collect(); c.str(&v.join(text(a[0]))) }),
    ("str.code", |c, a| match text(a[0]).chars().next() { Some(x) => c.some(x as u64, false), None => 1 }), ("str.from_code", |c, a| match char::from_u32(a[0] as u32) { Some(x) => { let s = c.str(x.encode_utf8(&mut [0; 4])); c.some(s, true) } None => 1 }),
    ("List.len", |_, a| len(a[0]) as u64),
    ("List.pop", |c, a| match c.h.pop(a[0]) { Some(v) => { let r = c.ty(a[1]).is_ref(); c.some(v, r) } None => 1 }),
    ("List.insert", |c, a| { let Some(i) = inside(c, a[0], a[1], 1) else { return 0 }; if c.ty(a[3]).is_ref() { dup(a[2]); } c.h.insert(a[0], i, a[2]); 0 }),
    ("List.remove", |c, a| match inside(c, a[0], a[1], 0) { Some(i) => c.h.remove(a[0], i), None => 0 }),
    ("List.clear", |c, a| { c.h.empty(a[0]); 0 }), ("List.reserve", |c, a| { if a[1] as i64 > 0 { if a[1] >= 1 << 40 { return c.fail("the list would be too long") } c.h.reserve(a[0], a[1] as usize) } 0 }),
    ("List.filled", |c, a| { let n = (a[0] as i64).max(0) as usize; if n as u64 >= 1 << 40 { return c.fail("the list would be too long") } let t = c.ty(a[2]); let l = c.h.list(t.elem(), t.is_ref(), n); for _ in 0..n { if t.is_ref() { dup(a[1]); } c.h.push(l, a[1]) } l }),
    ("List.get", |c, a| if a[1] < len(a[0]) as u64 { let v = at(a[0], a[1] as usize); let r = c.ty(a[2]).is_ref(); if r { dup(v); } c.some(v, r) } else { 1 }),
    ("List.slice", |c, a| { let n = len(a[0]) as i64; let (x, y) = ((a[1] as i64).clamp(0, n), (a[2] as i64).clamp(0, n)); c.h.slice(a[0], x as usize, y.max(x) as usize) }),
    ("List.concat", |c, a| { let l = c.h.list(obj(a[0]).sub, obj(a[0]).flag != 0, len(a[0]) + len(a[1])); c.h.append(l, a[0]); c.h.append(l, a[1]); l }),
    ("List.append", |c, a| { c.h.append(a[0], a[1]); 0 }),
    #[cfg(not(feature = "lite"))] ("List.contains", |c, a| elems(a[0]).any(|x| c.eq(x, a[1], a[2] as u32)) as u64),
    #[cfg(not(feature = "lite"))] ("List.sort", |c, a| { let mut l: Vec<u64> = elems(a[0]).collect(); match c.ty(a[1]) { RT::Int(IK::U64) => l.sort_unstable(), RT::Int(_) => l.sort_unstable_by_key(|x| *x as i64), _ => l.sort_by(|x, y| c.order(*x, *y, a[1])) } for (i, x) in l.into_iter().enumerate() { set_at(a[0], i, x) } 0 }),
    ("List.reverse", |c, a| { c.h.reverse(a[0]); 0 }),
    ("Map.len", |_, a| map_len(a[0]) as u64), ("Map.has", |c, a| c.h.map_get(a[0], key(a[0], a[1])).is_some() as u64),
    ("Map.get_or_", |c, a| c.h.map_get(a[0], key(a[0], a[1])).unwrap_or(a[2])),
    ("Map.get", |c, a| match c.h.map_get(a[0], key(a[0], a[1])) { Some(v) => { let r = c.ty(a[3]).is_ref(); if r { dup(v); } c.some(v, r) } None => 1 }),
    #[cfg(not(feature = "lite"))] ("Map.remove", |c, a| match c.h.map_remove(a[0], key(a[0], a[1])) { Some(v) => { let r = c.ty(a[3]).is_ref(); c.some(v, r) } None => 1 }),
    ("Map.keys", |c, a| { let s = c.ty(a[1]).is_ref(); let l: Vec<u64> = pairs(a[0]).map(|(k, _)| if s { dup(k) } else { k }).collect(); c.typed(a[1], &l) }),
    #[cfg(not(feature = "lite"))] ("Map.values", |c, a| { let r = c.ty(a[2]).is_ref(); let l: Vec<u64> = pairs(a[0]).map(|(_, v)| if r { dup(v) } else { v }).collect(); c.typed(a[2], &l) }),
];
