//! Memory and built-in functions. Both engines use exactly this code.
//! Every heap object has a count; all objects of a run are linked, so a run that stops half way is freed completely.
use crate::ir::*;
use indexmap::IndexMap;
use std::{alloc::Layout, fmt::Write as _, io::Write as _, ptr::null_mut};

pub const REC: u32 = 0; pub const LIST: u32 = 1; pub const STR: u32 = 2; pub const MAP: u32 = 3;
/// `a`,`b`,`c`: list and text = pointer, length, capacity; record = field count, then the fields start at `b`; map = pointer.
#[repr(C)] pub struct Obj { pub rc: i64, pub kind: u32, pub tag: u32, pub mask: u64, prev: *mut Obj, next: *mut Obj, pub a: u64, pub b: u64, pub c: u64 }
pub const O_TAG: i32 = 12; pub const O_A: i32 = 40; pub const O_B: i32 = 48;
const REC_HEAD: usize = 48;
#[derive(PartialEq, Eq, Clone, Debug)] pub enum K { I(i64), S(Box<str>) }
/// A key that is only looked at: finding a value never copies text.
#[derive(Clone, Copy)] enum Q<'a> { I(i64), S(&'a str) }
impl std::hash::Hash for K { fn hash<H: std::hash::Hasher>(&self, h: &mut H) { match self { K::I(i) => i.hash(h), K::S(s) => s.hash(h) } } }
impl std::hash::Hash for Q<'_> { fn hash<H: std::hash::Hasher>(&self, h: &mut H) { match self { Q::I(i) => i.hash(h), Q::S(s) => s.hash(h) } } }
impl indexmap::Equivalent<K> for Q<'_> { fn equivalent(&self, k: &K) -> bool { match (self, k) { (Q::I(a), K::I(b)) => a == b, (Q::S(a), K::S(b)) => **a == **b, _ => false } } }
fn look<'a>(v: u64, is_str: bool) -> Q<'a> { if is_str { Q::S(text(v)) } else { Q::I(v as i64) } }
/// Sets a value and gives back the old one.
fn put(m: &mut M, k: Q, v: u64) -> Option<u64> { if let Some(x) = m.get_mut(&k) { return Some(std::mem::replace(x, v)) } m.insert(match k { Q::I(i) => K::I(i), Q::S(s) => K::S(s.into()) }, v) }
pub type M = IndexMap<K, u64>;

#[repr(C)] pub struct Ctx {
    pub trap: u64, pub limit: u64, pub table: *const *const u8, pub out: [u64; 8], pub strs: *const u64, pub stop: *const std::sync::atomic::AtomicBool,
    head: *mut Obj, pub live: i64, pub prog: *const IProg, str_v: Vec<u64>, pub msg: String, pub site: u32,
    pub call: fn(&mut Ctx, u32, &[u64]) -> u64, pub engine: *const (), pub prov: Vec<Vec<u64>>, pub prov_stack: Vec<usize>, pub capture: Option<String>, buf: Vec<u8>, pub args: Vec<String>, rng: u64, deep: std::cell::Cell<bool>, cancel: std::sync::Arc<std::sync::atomic::AtomicBool>, pub plain: bool, lenient: bool, scratch: String,
}
pub const C_TRAP: i32 = 0; pub const C_LIMIT: i32 = 8; pub const C_TABLE: i32 = 16; pub const C_OUT: i32 = 24; pub const C_STRS: i32 = 88; pub const C_STOP: i32 = 96;
pub const TOO_DEEP: &str = "too many nested calls (does a function call itself without end?)";
/// Roughly where the stack of this thread is now.
#[inline(never)] pub fn here() -> u64 { let x = 0u8; std::hint::black_box(&x) as *const u8 as u64 }

#[inline(always)] pub fn heap(v: u64) -> bool { v & 1 == 0 && v != 0 }
#[inline(always)] fn o<'a>(v: u64) -> &'a mut Obj { unsafe { &mut *(v as *mut Obj) } }
pub fn dup(v: u64) -> u64 { if heap(v) { o(v).rc += 1 } v }
pub fn fields<'a>(v: u64) -> &'a mut [u64] { let x = v as *mut Obj; unsafe { std::slice::from_raw_parts_mut((x as *mut u8).add(REC_HEAD) as *mut u64, (*x).a as usize) } }
pub fn tag(v: u64) -> u64 { if v & 1 == 1 { v >> 1 } else { o(v).tag as u64 } }
pub fn items<'a>(v: u64) -> &'a [u64] { let x = o(v); if x.b == 0 { &[] } else { unsafe { std::slice::from_raw_parts(x.a as *const u64, x.b as usize) } } }
pub fn raw<'a>(v: u64) -> &'a [u8] { let x = o(v); if x.b == 0 { &[] } else { unsafe { std::slice::from_raw_parts(x.a as *const u8, x.b as usize) } } }
pub fn text<'a>(v: u64) -> &'a str { unsafe { std::str::from_utf8_unchecked(raw(v)) } }
pub fn map<'a>(v: u64) -> &'a mut M { unsafe { &mut *(o(v).a as *mut M) } }
/// Works on the list or text as an ordinary Rust vector.
fn with_vec<T: Copy, R>(v: u64, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
    // capacity 0 with a length: a text that lives inside its own object and has to move out before it can grow
    let x = o(v); let mut t = if x.c == 0 { if x.b == 0 { Vec::new() } else { unsafe { std::slice::from_raw_parts(x.a as *const T, x.b as usize) }.to_vec() } } else { unsafe { Vec::from_raw_parts(x.a as *mut T, x.b as usize, x.c as usize) } };
    let r = f(&mut t); let mut t = std::mem::ManuallyDrop::new(t); x.a = t.as_mut_ptr() as u64; x.b = t.len() as u64; x.c = t.capacity() as u64; r
}
fn key(v: u64, is_str: bool) -> K { if is_str { K::S(text(v).into()) } else { K::I(v as i64) } }

impl Ctx {
    pub fn new(prog: &IProg, call: fn(&mut Ctx, u32, &[u64]) -> u64, engine: *const ()) -> Box<Ctx> {
        let mut c = Box::new(Ctx { trap: 0, limit: 0, deep: false.into(), cancel: Default::default(), plain: false, lenient: false, scratch: String::new(), table: std::ptr::null(), out: [0; 8], strs: std::ptr::null(), stop: std::ptr::null(), head: null_mut(), live: 0, prog, str_v: vec![], msg: String::new(), site: 0, call, engine, prov: vec![vec![]; prog.ops.len()], prov_stack: vec![], capture: None, buf: vec![], args: vec![], rng: std::hash::BuildHasher::hash_one(&std::hash::RandomState::new(), 1u8) | 1 });
        c.set_cancel(Default::default()); c.reset(); c
    }
    /// Frees everything of the last run, whatever state it stopped in.
    pub fn reset(&mut self) {
        let mut p = self.head; while !p.is_null() { let n = unsafe { (*p).next }; self.free_one(p); p = n }
        self.head = null_mut(); self.live = 0; self.trap = 0; self.deep.set(false); self.msg.clear(); self.prov.iter_mut().for_each(|p| p.clear()); self.prov_stack.clear();
        self.str_v = self.prog().strs.iter().map(|s| self.str(s)).collect(); self.strs = self.str_v.as_ptr();
    }
    /// Objects still alive that the program made (constants not counted).
    pub fn leaked(&self) -> i64 { self.live - self.str_v.len() as i64 }
    /// Calls may use `size` bytes of stack from here on; a part stays free for the built-in functions.
    pub fn stack(&mut self, size: usize) { self.limit = here() - size as u64 + (size as u64 / 8).min(1 << 20) }
    /// True when a value is nested so deeply that following it would use up the stack.
    pub fn low(&self) -> bool { let l = here() < self.limit; if l { self.deep.set(true) } l }
    /// The flag that stops this run from outside.
    pub fn set_cancel(&mut self, f: std::sync::Arc<std::sync::atomic::AtomicBool>) { self.stop = std::sync::Arc::as_ptr(&f); self.cancel = f }
    pub fn cancel_flag(&self) -> std::sync::Arc<std::sync::atomic::AtomicBool> { self.cancel.clone() }
    pub fn cancelled(&self) -> bool { self.cancel.load(std::sync::atomic::Ordering::Relaxed) }
    pub fn after(&mut self) { if self.deep.get() { self.fail("the value is nested too deeply for this"); } if self.cancel.load(std::sync::atomic::Ordering::Relaxed) { self.fail("cancelled"); } }
    pub fn prog(&self) -> &'static IProg { unsafe { &*self.prog } }
    pub fn ty(&self, i: u64) -> &'static RT { &self.prog().types[i as usize] }
    pub fn fail(&mut self, m: impl Into<String>) -> u64 { if self.trap == 0 { self.trap = 1; self.msg = m.into(); } 0 }
    pub fn place(&self) -> &str { self.prog().sites.get(self.site as usize).map_or("", |s| s) }
    fn alloc(&mut self, size: usize, kind: u32, tag: u32, mask: u64) -> *mut Obj {
        unsafe {
            let p = std::alloc::alloc(Layout::from_size_align_unchecked(size, 8)) as *mut Obj; if p.is_null() { std::alloc::handle_alloc_error(Layout::new::<Obj>()) }
            (*p).rc = 1; (*p).kind = kind; (*p).tag = tag; (*p).mask = mask; (*p).prev = null_mut(); (*p).next = self.head; if !self.head.is_null() { (*self.head).prev = p } self.head = p; self.live += 1; p
        }
    }
    pub fn rec(&mut self, tag: u32, mask: u64, f: &[u64]) -> u64 { let p = self.alloc(REC_HEAD + 8 * f.len(), REC, tag, mask); unsafe { (*p).a = f.len() as u64 } fields(p as u64).copy_from_slice(f); p as u64 }
    pub fn str(&mut self, s: &str) -> u64 { self.copy(s.as_bytes()) }
    /// Text in one piece of memory: the letters follow right after the object.
    fn copy(&mut self, s: &[u8]) -> u64 { let room = s.len().next_multiple_of(8); if room > 1 << 16 { return self.bytes(s.to_vec()) } let p = self.alloc(64 + room, STR, room as u32, 0) as u64; let x = o(p); (x.a, x.b, x.c) = (p + 64, s.len() as u64, 0); unsafe { std::ptr::copy_nonoverlapping(s.as_ptr(), x.a as *mut u8, s.len()) } p }
    pub fn string(&mut self, s: String) -> u64 { self.bytes(s.into_bytes()) }
    /// Text or the inside of a `Bytes`; only `Bytes` may hold something that is not text.
    pub fn bytes(&mut self, s: Vec<u8>) -> u64 { let p = self.alloc(64, STR, 0, 0) as u64; let x = o(p); (x.a, x.b, x.c) = (0, 0, 0); with_vec(p, |v| *v = s); p }
    pub fn list(&mut self, refs: bool, l: Vec<u64>) -> u64 { let p = self.alloc(64, LIST, 0, refs as u64) as u64; let x = o(p); (x.a, x.b, x.c) = (0, 0, 0); with_vec(p, |v| *v = l); p }
    pub fn map(&mut self, str_key: bool, refs: bool, m: M) -> u64 { let p = self.alloc(64, MAP, str_key as u32, refs as u64) as u64; o(p).a = Box::into_raw(Box::new(m)) as u64; p }
    fn free_one(&mut self, p: *mut Obj) {
        unsafe {
            let x = &mut *p; let size = match x.kind {
                REC => REC_HEAD + 8 * x.a as usize, LIST => { if x.c != 0 { drop(Vec::from_raw_parts(x.a as *mut u64, 0, x.c as usize)) } 64 } STR => { if x.c != 0 { drop(Vec::from_raw_parts(x.a as *mut u8, 0, x.c as usize)) } 64 + x.tag as usize } _ => { drop(Box::from_raw(x.a as *mut M)); 64 } };
            std::alloc::dealloc(p as *mut u8, Layout::from_size_align_unchecked(size, 8)); self.live -= 1;
        }
    }
    pub fn release(&mut self, v: u64) {
        if !heap(v) { return } let x = o(v); x.rc -= 1; if x.rc > 0 { return }
        // a work list instead of recursion: long chains must not use up the stack
        let mut todo = vec![v];
        while let Some(v) = todo.pop() {
            let x = o(v); let mut kid = |c: u64| if heap(c) { let y = o(c); y.rc -= 1; if y.rc == 0 { todo.push(c) } };
            match x.kind { REC => if x.mask != 0 { for (i, f) in fields(v).iter().enumerate() { if x.mask >> i & 1 == 1 { kid(*f) } } }, LIST => if x.mask != 0 { items(v).iter().for_each(|c| kid(*c)) }, MAP => if x.mask != 0 { map(v).values().for_each(|c| kid(*c)) }, _ => {} }
            unsafe { if x.prev.is_null() { self.head = x.next } else { (*x.prev).next = x.next } if !x.next.is_null() { (*x.next).prev = x.prev } } self.free_one(v as *mut Obj)
        }
    }
    /// A value nobody else holds: the same one, or a copy of the top level.
    pub fn uniq(&mut self, v: u64) -> u64 {
        if !heap(v) || o(v).rc == 1 { return v }
        let x = o(v); let n = match x.kind {
            REC => { let f = fields(v).to_vec(); for (i, c) in f.iter().enumerate() { if x.mask >> i & 1 == 1 { dup(*c); } } self.rec(x.tag, x.mask, &f) }
            LIST => { let l = items(v).to_vec(); if x.mask != 0 { l.iter().for_each(|c| { dup(*c); }) } self.list(x.mask != 0, l) }
            STR => self.copy(raw(v)), _ => { let m = map(v).clone(); if x.mask != 0 { m.values().for_each(|c| { dup(*c); }) } self.map(x.tag != 0, x.mask != 0, m) } };
        o(v).rc -= 1; n
    }
    pub fn some(&mut self, v: u64, r: bool) -> u64 { self.rec(1, r as u64, &[v]) }
    pub fn ok(&mut self, v: u64, r: bool) -> u64 { self.rec(0, r as u64, &[v]) }
    pub fn bad(&mut self, m: String) -> u64 { let s = self.string(m); let e = self.rec(0, 1, &[s]); self.rec(1, 1, &[e]) }
    pub fn res<T>(&mut self, r: Result<T, String>, f: impl FnOnce(&mut Ctx, T) -> (u64, bool)) -> u64 { match r { Ok(v) => { let (v, r) = f(self, v); self.ok(v, r) } Err(e) => self.bad(e) } }
    fn strs(&mut self, v: impl Iterator<Item = String>) -> u64 { let l = v.map(|s| self.string(s)).collect(); self.list(true, l) }
    fn parts<'a>(&mut self, v: impl Iterator<Item = &'a str>) -> u64 { let l = v.map(|s| self.str(s)).collect(); self.list(true, l) }
    pub fn write(&mut self, s: &str) { if let Some(c) = &mut self.capture { c.push_str(s) } else { self.buf.extend_from_slice(s.as_bytes()); if self.buf.len() > 1 << 15 || std::io::IsTerminal::is_terminal(&std::io::stdout()) { self.flush() } } }
    pub fn flush(&mut self) { let mut h = std::io::stdout().lock(); if h.write_all(&self.buf).and_then(|_| h.flush()).is_err() { std::process::exit(1) } self.buf.clear() }
    fn rand(&mut self) -> u64 { self.rng = self.rng.wrapping_add(0x9E3779B97F4A7C15); let mut z = self.rng; z = (z ^ z >> 30).wrapping_mul(0xBF58476D1CE4E5B9); z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB); z ^ z >> 31 }

    // ---- values as text, and comparing
    pub fn show(&self, s: &mut String, v: u64, t: u32, top: bool) {
        if self.low() { return }
        match self.ty(t as u64) {
            RT::Unit => s.push_str("()"), RT::Bool => s.push_str(if v != 0 { "true" } else { "false" }), RT::Int(crate::types::IK::U64) => { let _ = write!(s, "{v}"); } RT::Int(_) => digits(s, v as i64), RT::F64 => { let _ = write!(s, "{:?}", f64::from_bits(v)); }
            RT::Str => if top { s.push_str(text(v)) } else { let _ = write!(s, "{:?}", text(v)); }, RT::Fn => s.push_str("fn"),
            RT::List(e) => { s.push('['); for (i, x) in items(v).iter().enumerate() { if i > 0 { s.push_str(", ") } self.show(s, *x, *e, false) } s.push(']') }
            RT::Map(_, e) => { s.push('['); if map(v).is_empty() { s.push(':') } for (i, (k, x)) in map(v).iter().enumerate() { if i > 0 { s.push_str(", ") } let _ = match k { K::I(n) => write!(s, "{n}: "), K::S(k) => write!(s, "{k:?}: ") }; self.show(s, *x, *e, false) } s.push(']') }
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
        match self.ty(t as u64) {
            RT::F64 => f64::from_bits(a) == f64::from_bits(b), RT::Str => a == b || raw(a) == raw(b),
            RT::List(e) => items(a).len() == items(b).len() && items(a).iter().zip(items(b)).all(|(x, y)| self.eq(*x, *y, *e)),
            RT::Map(_, e) => map(a).len() == map(b).len() && map(a).iter().all(|(k, x)| map(b).get(k).is_some_and(|y| self.eq(*x, *y, *e))),
            RT::Adt { vars, .. } => tag(a) == tag(b) && vars[tag(a) as usize].1.iter().enumerate().all(|(i, (_, t))| self.eq(fields(a)[i], fields(b)[i], *t)),
            _ => a == b,
        }
    }
    fn order(&self, a: u64, b: u64, t: u64) -> std::cmp::Ordering { match self.ty(t) { RT::Str => text(a).cmp(text(b)), RT::F64 => f64::from_bits(a).total_cmp(&f64::from_bits(b)), RT::Int(k) => k.wide(a as i64).cmp(&k.wide(b as i64)), _ => a.cmp(&b) } }

    // ---- JSON
    pub fn to_json(&self, v: u64, t: u32) -> serde_json::Value {
        use serde_json::Value as J; if self.low() { return J::Null }
        match self.ty(t as u64) {
            RT::Unit | RT::Fn => J::Null, RT::Bool => J::Bool(v != 0), RT::Int(k) => if k.wide(v as i64) > i64::MAX as i128 { J::from(v) } else { J::from(v as i64) }, RT::F64 => J::from(f64::from_bits(v)), RT::Str => J::from(text(v)),
            RT::List(e) => J::Array(items(v).iter().map(|x| self.to_json(*x, *e)).collect()), RT::Map(_, e) => J::Object(map(v).iter().map(|(k, x)| (match k { K::I(i) => i.to_string(), K::S(s) => s.to_string() }, self.to_json(*x, *e))).collect()),
            RT::Adt { name, st, vars } => { let (n, fs) = &vars[tag(v) as usize]; let one = |i: usize| self.to_json(fields(v)[i], fs[i].1);
                if name == "Bytes" { J::from(crate::native::b64(raw(fields(v)[0]))) } else if name == "Option" { if fs.is_empty() { J::Null } else { one(0) } } else if *st { J::Object(fs.iter().enumerate().filter(|(i, f)| !(fields(v)[*i] == 1 && matches!(self.ty(f.1 as u64), RT::Adt { name, .. } if name == "Option"))).map(|(i, f)| (f.0.clone(), one(i))).collect()) } else if fs.is_empty() { J::from(n.as_str()) } else { let x = if fs.len() == 1 { one(0) } else { J::Array((0..fs.len()).map(one).collect()) }; J::Object([(n.clone(), x)].into_iter().collect()) } }
        }
    }
    /// Builds a value of type `t`; the message names the exact field that does not match.
    pub fn from_json(&mut self, j: &serde_json::Value, t: u32, at: &str) -> Result<u64, String> {
        use serde_json::Value as J;
        let kind = match j { J::Null => "null", J::Bool(_) => "true/false", J::Number(_) => "a number", J::String(_) => "text", J::Array(_) => "a list", J::Object(_) => "an object" };
        let e = |w: &str| Err(format!("{}: expected {w}, found {kind}", if at.is_empty() { "JSON" } else { at }));
        let sub = |f: &str| if at.is_empty() { f.to_string() } else { format!("{at}.{f}") };
        Ok(match self.ty(t as u64) {
            RT::Unit => 0, RT::Bool => match j { J::Bool(b) => *b as u64, J::Number(n) if self.lenient && (n.as_i64() == Some(0) || n.as_i64() == Some(1)) => n.as_u64().unwrap(), _ => return e("true or false") }, RT::Str => match j { J::String(s) => self.str(s), _ => return e("text") }, RT::F64 => match j.as_f64().or_else(|| if self.lenient { j.as_str()?.parse().ok() } else { None }) { Some(f) => f.to_bits(), None => return e("a number") },
            RT::Int(k) => match j.as_i64().map(|x| x as i128).or(j.as_u64().map(|x| x as i128)) { Some(x) if k.fits(x) => x as i64 as u64, _ => return if j.is_number() { Err(format!("{}: {j} does not fit in {}", if at.is_empty() { "JSON" } else { at }, k.name())) } else { e("a whole number") } },
            RT::List(x) => { let J::Array(a) = j else { return e("a list") }; let mut l = vec![]; for (i, y) in a.iter().enumerate() { l.push(self.from_json(y, *x, &format!("{at}[{i}]"))?) } self.list(self.ty(*x as u64).is_ref(), l) }
            RT::Map(k, x) => { let J::Object(a) = j else { return e("an object") }; let s = matches!(self.ty(*k as u64), RT::Str); let mut m = M::new(); for (n, y) in a { let v = self.from_json(y, *x, &sub(n))?; m.insert(if s { K::S(n.as_str().into()) } else { match n.parse() { Ok(i) => K::I(i), Err(_) => return Err(format!("{}: the key is not a whole number", sub(n))) } }, v); } self.map(s, self.ty(*x as u64).is_ref(), m) }
            RT::Adt { name, st, vars } => {
                if name == "Bytes" { let Some(v) = j.as_str().and_then(crate::native::unb64) else { return e("base64 text") }; let s = self.bytes(v); return Ok(self.rec(0, 1, &[s])) }
                if name == "Option" { return if j.is_null() { Ok(1) } else { let t = vars[1].1[0].1; let v = self.from_json(j, t, at)?; Ok(self.some(v, self.ty(t as u64).is_ref())) } }
                let null = J::Null; let (vi, fs, get): (usize, _, Vec<(String, &J)>) = if *st { let J::Object(a) = j else { return e("an object") }; (0, &vars[0].1, vars[0].1.iter().map(|f| (sub(&f.0), a.get(&f.0).unwrap_or(&null))).collect()) }
                else { let (n, x) = match j { J::String(s) => (s, None), J::Object(a) if a.len() == 1 => { let (k, v) = a.iter().next().unwrap(); (k, Some(v)) } _ => return e(name) }; let Some(i) = vars.iter().position(|v| &v.0 == n) else { return Err(format!("{}: {name} has no variant {n}", if at.is_empty() { "JSON" } else { at })) }; let fs = &vars[i].1;
                    if fs.len() == 1 { (i, fs, vec![(sub(n), x.unwrap_or(&null))]) } else { let a = x.and_then(|x| x.as_array()).map_or(vec![], |a| a.iter().collect()); if a.len() != fs.len() { return Err(format!("{}: {n} holds {} values", if at.is_empty() { "JSON" } else { at }, fs.len())) } (i, fs, a.into_iter().map(|x| (sub(n), x)).collect()) } };
                if fs.is_empty() && !*st { return Ok((vi as u64) << 1 | 1) }
                let mut mask = 0; let mut o = vec![]; for (i, ((p, x), f)) in get.iter().zip(fs).enumerate() { if x.is_null() && *st && !matches!(self.ty(f.1 as u64), RT::Adt { name, .. } if name == "Option") { return Err(format!("{p}: missing")) } if self.ty(f.1 as u64).is_ref() { mask |= 1 << i } o.push(self.from_json(x, f.1, p)?) } self.rec(vi as u32, mask, &o)
            }
            RT::Fn => return e("a function"),
        })
    }
    /// Like `from_json`; when it fails, the parts that were already built are freed (they are the newest objects).
    pub fn decode(&mut self, j: &serde_json::Value, t: u32) -> Result<u64, String> {
        let mark = self.head; let r = self.from_json(j, t, "");
        if r.is_err() { while self.head != mark { let p = self.head; unsafe { self.head = (*p).next } self.free_one(p) } if !mark.is_null() { unsafe { (*mark).prev = null_mut() } } } r
    }
    /// JSON Schema of a type: this is how a model learns what a tool expects.
    pub fn schema(&self, t: u32) -> serde_json::Value {
        use serde_json::json;
        match self.ty(t as u64) { RT::Bool => json!({"type": "boolean"}), RT::Int(_) => json!({"type": "integer"}), RT::F64 => json!({"type": "number"}), RT::Str => json!({"type": "string"}), RT::List(e) => json!({"type": "array", "items": self.schema(*e)}), RT::Map(_, e) => json!({"type": "object", "additionalProperties": self.schema(*e)}),
            RT::Adt { name, vars, .. } if name == "Option" => self.schema(vars[1].1[0].1),
            RT::Adt { st: true, vars, .. } => { let req: Vec<_> = vars[0].1.iter().filter(|f| !matches!(self.ty(f.1 as u64), RT::Adt { name, .. } if name == "Option")).map(|f| f.0.clone()).collect(); json!({"type": "object", "properties": vars[0].1.iter().map(|f| (f.0.clone(), self.schema(f.1))).collect::<serde_json::Map<_, _>>(), "required": req}) }
            RT::Adt { vars, .. } if vars.iter().all(|v| v.1.is_empty()) => json!({"type": "string", "enum": vars.iter().map(|v| v.0.clone()).collect::<Vec<_>>()}), _ => json!({}) }
    }
    // ---- property tests: a value is built from a tape of numbers, smaller numbers give simpler values
    pub fn gen_value(&mut self, t: u32, r: Option<(i128, i128)>, tape: &mut Tape, depth: u32) -> u64 {
        match self.ty(t as u64) {
            RT::Unit | RT::Fn => 0, RT::Bool => tape.next() & 1, RT::F64 => { let n = tape.next(); (if n % 8 == 7 { f64::from_bits(tape.next()) } else { (n >> 3 & 0xFFFF) as f64 / 4.0 * if tape.next() & 1 == 1 { -1.0 } else { 1.0 } }).to_bits() }
            RT::Int(k) => { let (a, b) = r.unwrap_or(k.range()); let zero = a.max(0).min(b); let n = tape.next(); let size = n & 7; let raw = (n >> 4) as i128; let span = match size { 0..=2 => 16, 3..=5 => 1000, _ => i128::MAX }; let neg = n >> 3 & 1 == 1 && a < 0; let room = if neg { zero - a } else { b - zero }; let d = raw % room.min(span - 1).saturating_add(1).max(1); (if neg { zero - d } else { zero + d }) as i64 as u64 }
            RT::Str => { let n = tape.next() % 9; let s = (0..n).map(|_| { let c = tape.next(); match c & 7 { 0..=4 => (b'a' + (c >> 3) as u8 % 26) as char, 5 => [' ', '\n', '"', '0', '9', '{'][(c >> 3) as usize % 6], 6 => ['س', 'ل', 'ا', 'م', 'é', '中'][(c >> 3) as usize % 6], _ => char::from_u32((c >> 3) as u32 % 0x11_0000).unwrap_or('🐉') } }).collect(); self.string(s) }
            RT::List(e) => { let n = if depth > 3 { 0 } else { tape.next() % 9 }; let l = (0..n).map(|_| self.gen_value(*e, None, tape, depth + 1)).collect(); self.list(self.ty(*e as u64).is_ref(), l) }
            RT::Map(k, e) => { let n = if depth > 3 { 0 } else { tape.next() % 6 }; let s = matches!(self.ty(*k as u64), RT::Str); let mut m = M::new(); for _ in 0..n { let a = self.gen_value(*k, None, tape, depth + 1); let v = self.gen_value(*e, None, tape, depth + 1); if let Some(old) = m.insert(key(a, s), v) { if self.ty(*e as u64).is_ref() { self.release(old) } } if s { self.release(a) } } self.map(s, self.ty(*e as u64).is_ref(), m) }
            RT::Adt { st, vars, .. } => { let vi = if vars.len() == 1 { 0 } else { let n = tape.next() as usize; if depth > 4 { vars.iter().position(|v| v.1.is_empty()).unwrap_or(n % vars.len()) } else { n % vars.len() } }; let fs = &vars[vi].1; if fs.is_empty() && !*st { return (vi as u64) << 1 | 1 } let mut m = 0; let v: Vec<u64> = fs.iter().enumerate().map(|(i, f)| { if self.ty(f.1 as u64).is_ref() { m |= 1 << i } self.gen_value(f.1, None, tape, depth + 1) }).collect(); self.rec(vi as u32, m, &v) }
        }
    }
}
impl Drop for Ctx { fn drop(&mut self) { let mut p = self.head; while !p.is_null() { let n = unsafe { (*p).next }; self.free_one(p); p = n } } }
pub struct Tape { pub v: Vec<u64>, pub i: usize, pub rng: u64 }
impl Tape { pub fn next(&mut self) -> u64 { if self.i == self.v.len() { self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17; self.v.push(if self.i < 4096 { self.rng >> 1 } else { 0 }) } self.i += 1; self.v[self.i - 1] } }

/// Whole numbers as text without the general formatting machinery.
fn digits(s: &mut String, v: i64) { let mut b = [0u8; 20]; let mut i = 20; let mut n = v.unsigned_abs(); loop { i -= 1; b[i] = b'0' + (n % 10) as u8; n /= 10; if n == 0 { break } } if v < 0 { s.push('-') } s.push_str(std::str::from_utf8(&b[i..]).unwrap()) }
pub type F = fn(&mut Ctx, &[u64]) -> u64;
pub fn id(n: &str) -> u16 { TABLE.iter().position(|x| x.0 == n).unwrap_or_else(|| panic!("no built-in function `{n}`")) as u16 }
fn f(v: u64) -> f64 { f64::from_bits(v) }
fn ch_at(s: &str, n: i64) -> usize { if n <= 0 { 0 } else { s.char_indices().nth(n as usize).map_or(s.len(), |x| x.0) } }
pub fn io<T>(r: std::io::Result<T>, p: &str) -> Result<T, String> { r.map_err(|e| format!("{p}: {}", match e.kind() { std::io::ErrorKind::NotFound => "not found".into(), std::io::ErrorKind::PermissionDenied => "permission denied".into(), _ => e.to_string() })) }
fn at(c: &mut Ctx, l: u64, i: u64, extra: usize) -> Option<usize> { let n = items(l).len() + extra; if (i as i64) < 0 || i as usize >= n { let len = items(l).len(); c.fail(format!("position {} is outside the list, it has {len} element(s)", i as i64)); None } else { Some(i as usize) } }
macro_rules! math { ($($n:literal $f:expr),*) => { &[$(($n, |_, a| { let g: fn(f64) -> f64 = $f; g(f(a[0])).to_bits() })),*] } }
const MATH: &[(&str, F)] = math!["f64.sqrt" f64::sqrt, "f64.floor" f64::floor, "f64.ceil" f64::ceil, "f64.round" f64::round, "f64.sin" f64::sin, "f64.cos" f64::cos, "f64.tan" f64::tan, "f64.exp" f64::exp, "f64.ln" f64::ln];

pub static TABLE: std::sync::LazyLock<Vec<(&'static str, F)>> = std::sync::LazyLock::new(|| [BASE, MATH, crate::svc::TABLE, crate::task::TABLE, crate::native::TABLE, crate::os::TABLE].concat());
const BASE: &[(&str, F)] = &[
    ("%provide", |c, a| { for p in a.chunks(2) { c.prov[p[0] as usize].push(p[1]); c.prov_stack.push(p[0] as usize) } 0 }),
    ("%unprovide", |c, a| { // the newest `provide` block: its operations are the ones on top
        let n = a[0] as usize; let ops = c.prov_order(n); for o in ops { let v = c.prov[o].pop().unwrap(); c.release(v) } 0 }),
    ("%service", |c, a| match c.prov[a[0] as usize].last() { Some(1) => { let n = &c.prog().ops[a[0] as usize]; c.fail(format!("`{n}` was used, but this `provide` does not define it")) } Some(v) => *v, None => 0 }),
    ("%missing", |c, a| { let n = &c.prog().ops[a[0] as usize]; c.fail(format!("nothing provides `{n}` here")) }),
    ("%concat", |c, a| { let mut s = std::mem::take(&mut c.scratch); s.clear(); for p in a.chunks(2) { c.show(&mut s, p[0], p[1] as u32, true) } let r = if s.len() > 1 << 16 { return c.string(s) } else { c.str(&s) }; c.scratch = s; r }),
    ("%list", |c, a| c.list(a[0] != 0, a[1..].to_vec())),
    ("%map", |c, a| { let (s, r) = (matches!(c.ty(a[0]), RT::Str), c.ty(a[1]).is_ref()); let mut m = M::new(); for p in a[2..].chunks(2) { if let Some(old) = m.insert(key(p[0], s), p[1]) { if r { c.release(old) } } if s { c.release(p[0]) } } c.map(s, r, m) }),
    ("%map_at", |c, a| { let s = matches!(c.ty(a[2]), RT::Str); match map(a[0]).get(&look(a[1], s)) { Some(v) => *v, None => { let mut t = String::new(); c.show(&mut t, a[1], a[2] as u32, false); c.fail(format!("the map has no key {t}")) } } }),
    ("%map_raw", |c, a| { let s = matches!(c.ty(a[3]), RT::Str); put(map(a[0]), look(a[1], s), a[2]); 0 }),
    ("%map_set", |c, a| { let s = matches!(c.ty(a[3]), RT::Str); if let Some(old) = put(map(a[0]), look(a[1], s), a[2]) { if c.ty(a[4]).is_ref() { c.release(old) } } 0 }),
    ("%assert", |c, a| if a.is_empty() { c.fail("assert failed") } else { let (mut x, mut y) = (String::new(), String::new()); c.show(&mut x, a[1], a[3] as u32, false); c.show(&mut y, a[2], a[3] as u32, false); let op = ["+", "-", "*", "/", "%", "==", "!=", "<", "<=", ">", ">="][a[0] as usize]; c.fail(format!("assert failed: {x} {op} {y}")) }),
    ("%eq", |c, a| c.eq(a[0], a[1], a[2] as u32) as u64),
    ("%frem", |_, a| (f(a[0]) % f(a[1])).to_bits()),
    ("%cmp", |_, a| text(a[0]).cmp(text(a[1])) as i64 as u64),
    ("print", |c, a| { let mut s = String::new(); c.show(&mut s, a[0], a[1] as u32, true); s.push('\n'); c.write(&s); 0 }),
    ("panic", |c, a| c.fail(text(a[0]))),
    ("assume", |c, a| if a[0] == 0 { c.fail("%assume") } else { 0 }),
    ("abs", |c, a| match c.ty(a[1]) { RT::F64 => f(a[0]).abs().to_bits(), RT::Int(k) => { let v = k.wide(a[0] as i64).abs(); if k.fits(v) { v as u64 } else { c.fail(format!("{v} does not fit in {}", k.name())) } } _ => 0 }),
    ("zero", |_, _| 0),
    ("div_ceil", |c, a| { let RT::Int(k) = c.ty(a[2]) else { return 0 }; let (x, y) = (k.wide(a[0] as i64), k.wide(a[1] as i64)); if y == 0 { return c.fail("division by zero") } let q = x.div_euclid(y); let r = if x.rem_euclid(y) != 0 && y > 0 { q + 1 } else if y < 0 { -(x.div_euclid(-y)) } else { q }; r as i64 as u64 }),
    ("bit_and", |_, a| a[0] & a[1]), ("bit_or", |_, a| a[0] | a[1]), ("bit_xor", |_, a| a[0] ^ a[1]),
    ("shift_left", |c, a| { let RT::Int(k) = c.ty(a[2]) else { return 0 }; if a[1] >= 64 { return c.fail("shift by 64 or more") } let v = k.wide(a[0] as i64) << a[1]; if k.fits(v) { v as u64 } else { c.fail(format!("the result does not fit in {}", k.name())) } }),
    ("shift_right", |c, a| { let RT::Int(k) = c.ty(a[2]) else { return 0 }; if a[1] >= 64 { return c.fail("shift by 64 or more") } (k.wide(a[0] as i64) >> a[1]) as u64 }),
    ("f64.pow", |_, a| f(a[0]).powf(f(a[1])).to_bits()), ("f64.is_nan", |_, a| f(a[0]).is_nan() as u64),
    ("str.len", |_, a| text(a[0]).chars().count() as u64), ("str.bytes", |_, a| text(a[0]).len() as u64),
    ("str.push", |_, a| { let s = text(a[1]).as_bytes().to_vec(); with_vec(a[0], |v: &mut Vec<u8>| v.extend(s)); 0 }),
    ("str.slice", |c, a| { let s = text(a[0]); let (x, y) = (ch_at(s, a[1] as i64), ch_at(s, a[2] as i64)); c.str(if x < y { &s[x..y] } else { "" }) }),
    ("str.chars", |c, a| c.parts(text(a[0]).split_inclusive(|_| true))), ("str.lines", |c, a| c.parts(text(a[0]).lines())), ("str.words", |c, a| c.parts(text(a[0]).split_whitespace())),
    ("str.split", |c, a| if text(a[1]).is_empty() { c.parts(text(a[0]).split_inclusive(|_| true)) } else { c.parts(text(a[0]).split(text(a[1]))) }),
    ("str.trim", |c, a| c.str(text(a[0]).trim())), ("str.upper", |c, a| c.string(text(a[0]).to_uppercase())), ("str.lower", |c, a| c.string(text(a[0]).to_lowercase())),
    ("str.replace", |c, a| c.string(text(a[0]).replace(text(a[1]), text(a[2])))), ("str.repeat", |c, a| if a[1] as i64 > 0 && (text(a[0]).len() as u128 * a[1] as u128) > 1 << 32 { c.fail("the text would be too long") } else { c.string(text(a[0]).repeat((a[1] as i64).max(0) as usize)) }),
    ("str.contains", |_, a| text(a[0]).contains(text(a[1])) as u64), ("str.starts_with", |_, a| text(a[0]).starts_with(text(a[1])) as u64), ("str.ends_with", |_, a| text(a[0]).ends_with(text(a[1])) as u64),
    ("str.find", |c, a| match text(a[0]).find(text(a[1])) { Some(i) => { let n = text(a[0])[..i].chars().count() as u64; c.some(n, false) } None => 1 }),
    ("str.to_i64", |c, a| match text(a[0]).trim().parse::<i64>() { Ok(v) => c.some(v as u64, false), Err(_) => 1 }), ("str.to_f64", |c, a| match text(a[0]).trim().parse::<f64>() { Ok(v) => c.some(v.to_bits(), false), Err(_) => 1 }),
    ("str.join", |c, a| { let v: Vec<&str> = items(a[1]).iter().map(|x| text(*x)).collect(); c.string(v.join(text(a[0]))) }),
    ("str.code", |c, a| match text(a[0]).chars().next() { Some(x) => c.some(x as u64, false), None => 1 }), ("str.from_code", |c, a| match char::from_u32(a[0] as u32) { Some(x) => { let s = c.string(x.into()); c.some(s, true) } None => 1 }),
    ("List.len", |_, a| items(a[0]).len() as u64),
    ("List.push", |c, a| { if c.ty(a[2]).is_ref() { dup(a[1]); } with_vec(a[0], |v| v.push(a[1])); 0 }),
    ("List.pop", |c, a| match with_vec(a[0], |v: &mut Vec<u64>| v.pop()) { Some(v) => { let r = c.ty(a[1]).is_ref(); c.some(v, r) } None => 1 }),
    ("List.insert", |c, a| { let Some(i) = at(c, a[0], a[1], 1) else { return 0 }; if c.ty(a[3]).is_ref() { dup(a[2]); } with_vec(a[0], |v| v.insert(i, a[2])); 0 }),
    ("List.remove", |c, a| match at(c, a[0], a[1], 0) { Some(i) => with_vec(a[0], |v: &mut Vec<u64>| v.remove(i)), None => 0 }),
    ("List.clear", |c, a| { let l = with_vec(a[0], |v: &mut Vec<u64>| std::mem::take(v)); if c.ty(a[1]).is_ref() { l.into_iter().for_each(|x| c.release(x)) } 0 }),
    ("List.get", |c, a| match items(a[0]).get(a[1] as usize) { Some(v) if a[1] as i64 >= 0 => { let r = c.ty(a[2]).is_ref(); if r { dup(*v); } c.some(*v, r) } _ => 1 }),
    ("List.slice", |c, a| { let l = items(a[0]); let n = l.len() as i64; let (x, y) = ((a[1] as i64).clamp(0, n), (a[2] as i64).clamp(0, n)); let v = if x < y { l[x as usize..y as usize].to_vec() } else { vec![] }; let r = c.ty(a[3]).is_ref(); if r { v.iter().for_each(|x| { dup(*x); }) } c.list(r, v) }),
    ("List.concat", |c, a| { let v = [items(a[0]), items(a[1])].concat(); let r = c.ty(a[2]).is_ref(); if r { v.iter().for_each(|x| { dup(*x); }) } c.list(r, v) }),
    ("List.contains", |c, a| items(a[0]).iter().any(|x| c.eq(*x, a[1], a[2] as u32)) as u64),
    ("List.sort", |c, a| { let mut l = with_vec(a[0], |v: &mut Vec<u64>| std::mem::take(v)); l.sort_by(|x, y| c.order(*x, *y, a[1])); with_vec(a[0], |v| *v = l); 0 }),
    ("List.reverse", |_, a| { with_vec(a[0], |v: &mut Vec<u64>| v.reverse()); 0 }),
    ("Map.len", |_, a| map(a[0]).len() as u64), ("Map.has", |c, a| map(a[0]).contains_key(&look(a[1], matches!(c.ty(a[2]), RT::Str))) as u64),
    ("Map.get", |c, a| match map(a[0]).get(&look(a[1], matches!(c.ty(a[2]), RT::Str))) { Some(v) => { let r = c.ty(a[3]).is_ref(); if r { dup(*v); } c.some(*v, r) } None => 1 }),
    ("Map.remove", |c, a| match map(a[0]).shift_remove(&look(a[1], matches!(c.ty(a[2]), RT::Str))) { Some(v) => { let r = c.ty(a[3]).is_ref(); c.some(v, r) } None => 1 }),
    ("Map.keys", |c, a| { let s = matches!(c.ty(a[1]), RT::Str); let l = map(a[0]).keys().map(|k| match k { K::I(i) => *i as u64, K::S(s) => c.str(s) }).collect(); c.list(s, l) }),
    ("Map.values", |c, a| { let r = c.ty(a[2]).is_ref(); let l: Vec<u64> = map(a[0]).values().copied().collect(); if r { l.iter().for_each(|x| { dup(*x); }) } c.list(r, l) }),
    ("Json.encode", |c, a| { let j = c.to_json(a[0], a[1] as u32); c.string(j.to_string()) }), ("Json.pretty", |c, a| { let j = c.to_json(a[0], a[1] as u32); c.string(serde_json::to_string_pretty(&j).unwrap()) }),
    ("Json.decode", |c, a| { let r = serde_json::from_str(text(a[0])).map_err(|e| format!("not valid JSON: {e}")).and_then(|j| c.decode(&j, a[1] as u32)); let f = c.ty(a[1]).is_ref(); c.res(r, |_, v| (v, f)) }),
    ("rows_", |c, a| { c.lenient = true; let r = serde_json::from_str(text(a[0])).map_err(|e| e.to_string()).and_then(|j| c.decode(&j, a[1] as u32)); c.lenient = false; let f = c.ty(a[1]).is_ref(); c.res(r, |_, v| (v, f)) }),
    ("Json.schema", |c, a| { let j = c.schema(a[1] as u32); c.string(j.to_string()) }),
    ("Clock.now_ms", |_, _| std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)), ("Clock.sleep_ms", |c, a| { c.flush(); let end = std::time::Instant::now() + std::time::Duration::from_millis((a[0] as i64).max(0) as u64); loop { let left = end.saturating_duration_since(std::time::Instant::now()); if left.is_zero() || c.cancel.load(std::sync::atomic::Ordering::Relaxed) { return 0 } std::thread::sleep(left.min(std::time::Duration::from_millis(20))) } }),
    ("Random.int", |c, a| { let (x, y) = (a[0] as i64 as i128, a[1] as i64 as i128); if y < x { return c.fail("Random.int: the end is before the start") } (x + (c.rand() as i128) % (y - x + 1)) as i64 as u64 }), ("Random.float", |c, _| ((c.rand() >> 11) as f64 / (1u64 << 53) as f64).to_bits()),
    ("Env.get", |c, a| match std::env::var(text(a[0])) { Ok(v) => { let s = c.string(v); c.some(s, true) } Err(_) => 1 }), ("Env.args", |c, _| { let a = c.args.clone(); c.strs(a.into_iter()) }),
    ("Console.read_line", |c, _| { c.flush(); let mut s = String::new(); match std::io::stdin().read_line(&mut s) { Ok(n) if n > 0 => { let s = c.str(s.trim_end_matches(['\n', '\r'])); c.some(s, true) } _ => 1 } }),
    ("Fs.read", |c, a| { let p = text(a[0]); let r = io(std::fs::read(p), p).and_then(|b| String::from_utf8(b).map_err(|_| format!("{p}: not a text file"))); c.res(r, |c, s| (c.string(s), true)) }),
    ("Fs.write", |c, a| { let p = text(a[0]); let r = io(std::fs::write(p, text(a[1])), p); c.res(r, |_, _| (0, false)) }), ("Fs.append", |c, a| { let p = text(a[0]); let r = io(std::fs::OpenOptions::new().append(true).create(true).open(p).and_then(|mut f| f.write_all(text(a[1]).as_bytes())), p); c.res(r, |_, _| (0, false)) }),
    ("Fs.exists", |_, a| std::path::Path::new(text(a[0])).exists() as u64), ("Fs.remove", |c, a| { let p = text(a[0]); let r = io(std::fs::remove_file(p), p); c.res(r, |_, _| (0, false)) }), ("Fs.make_dir", |c, a| { let p = text(a[0]); let r = io(std::fs::create_dir_all(p), p); c.res(r, |_, _| (0, false)) }),
    ("Fs.list", |c, a| { let p = text(a[0]); let r = io(std::fs::read_dir(p).and_then(|d| d.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<Vec<_>, _>>()), p); c.res(r, |c, mut v| { v.sort(); (c.strs(v.into_iter()), true) }) }),
];
impl Ctx { fn prov_order(&mut self, n: usize) -> Vec<usize> { self.prov_stack.split_off(self.prov_stack.len() - n) } }
