//! The services around the core: what a running program has (memory, output, mocks, limits), JSON, and the table of
//! built-in functions. Both engines use exactly this code. Memory and values themselves are in the crate `zurvan-core`.
use crate::{host, ir::*, wait::*};
use std::sync::{Arc, atomic::{AtomicU64, AtomicU8, Ordering::SeqCst}};
use std::{io::Write as _, mem::offset_of};
pub use zurvan_core::{Heap, IK, Key, P, room, set_len, ascii, at, data, dup, elems, fields, heap, here, items, key, len, map_len, pairs, peek, poke, raw, set_at, tag, text};
use zurvan_core::Page;
#[path = "rt/base.rs"] pub mod base;

#[repr(C)] pub struct Ctx {
    pub trap: u64, pub limit: AtomicU64, pub table: *const *const u8, pub out: [u64; 8], pub strs: *const u64,
    /// Not 0: somebody wants this task to stop or to make room. Loops look at it.
    pub poke: AtomicU8,
    /// 1: this processor has registers for four numbers (AVX); loops look at it.
    pub avx: u8,
    /// Light tasks: the big stack of the thread (0: this is no light task), the place on the own stack, why it left (`wait.rs`), the next call and its result.
    pub native: u64, pub sp: u64, pub parked: u64, pub go: [u64; 7], pub entry: *const u8, pub result: u64,
    /// What machine code calls, and room for the parameters that do not fit in registers.
    pub help: [*const (); HELPS], pub real: [*const (); HELPS], pub more: [u64; MORE],
    pub h: Heap, pub prog: *const IProg, pub msg: String, pub site: u32,
    pub call: fn(&mut Ctx, u32, &[u64]) -> u64, pub engine: *const (), pub prov: Vec<Vec<u64>>, pub prov_stack: Vec<usize>, pub capture: Option<String>, buf: Vec<u8>, pub args: Vec<String>, rng: u64, deep: std::cell::Cell<bool>, stop: Arc<Stop>, pub plain: bool, lenient: bool, scratch: String,
    /// How far down the stack may go; `limit` is the same, unless somebody poked. `native_floor`: the same for the big stack.
    pub floor: u64, pub native_floor: u64, pub stack: *const (), pub waker: Option<Waker>, bell: Option<Arc<Bell>>, pub op: Option<Box<dyn std::any::Any + Send>>,
    /// A database connection that belongs to this task, because a transaction is open or because the task has a thread of its own.
    pub db: Option<Box<dyn std::any::Any + Send>>,
    /// Which limits of packages count right now (numbers in `IProg::limits`).
    pub limits: Vec<u32>,
}
unsafe impl Send for Ctx {}
impl Drop for Ctx { fn drop(&mut self) { self.stop.leave(self); } }
pub const HELPS: usize = 10;
/// Where machine code finds things.
pub const C_TRAP: i32 = offset_of!(Ctx, trap) as i32; pub const C_LIMIT: i32 = offset_of!(Ctx, limit) as i32; pub const C_TABLE: i32 = offset_of!(Ctx, table) as i32; pub const C_OUT: i32 = offset_of!(Ctx, out) as i32; pub const C_STRS: i32 = offset_of!(Ctx, strs) as i32; pub const C_POKE: i32 = offset_of!(Ctx, poke) as i32; pub const C_NATIVE: i32 = offset_of!(Ctx, native) as i32; pub const C_SP: i32 = offset_of!(Ctx, sp) as i32; pub const C_PARKED: i32 = offset_of!(Ctx, parked) as i32; pub const C_GO: i32 = offset_of!(Ctx, go) as i32; pub const C_ENTRY: i32 = offset_of!(Ctx, entry) as i32; pub const C_RESULT: i32 = offset_of!(Ctx, result) as i32; pub const C_REAL: i32 = offset_of!(Ctx, real) as i32;
pub const C_NOW: i32 = (offset_of!(Ctx, h) + offset_of!(Heap, now)) as i32; pub const P_FREE: i32 = offset_of!(Page, free) as i32; pub const P_USED: i32 = offset_of!(Page, used) as i32;
pub const C_AVX: i32 = offset_of!(Ctx, avx) as i32;
pub const MORE: usize = 64; pub const C_HELP: i32 = offset_of!(Ctx, help) as i32; pub const C_MORE: i32 = offset_of!(Ctx, more) as i32;
#[cfg(not(target_arch = "wasm32"))] use crate::x64::HELP; #[cfg(target_arch = "wasm32")] const HELP: [*const (); HELPS] = [std::ptr::null(); HELPS];
pub const TOO_DEEP: &str = "too many nested calls (does a function call itself without end?)";
fn random() -> u64 { host::number() }
fn avx() -> u8 { #[cfg(target_arch = "x86_64")] { static HAS: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| std::arch::is_x86_feature_detected!("avx") && !std::env::var("ZURVAN_WITHOUT").is_ok_and(|v| v.split(',').any(|x| x == "avx"))); *HAS as u8 } #[cfg(not(target_arch = "x86_64"))] { 0 } }

impl Ctx {
    pub fn new(prog: &IProg, strs: *const u64, call: fn(&mut Ctx, u32, &[u64]) -> u64, engine: *const ()) -> Box<Ctx> {
        let mut c = Box::new(Ctx { trap: 0, limit: 0.into(), poke: 0.into(), avx: avx(), native: 0, sp: 0, parked: 0, go: [0; 7], entry: std::ptr::null(), result: 0, floor: 0, native_floor: 0, stack: std::ptr::null(), waker: None, bell: None, op: None, db: None, limits: vec![], deep: false.into(), stop: Default::default(), plain: false, lenient: false, scratch: String::new(), table: std::ptr::null(), out: [0; 8], strs, help: HELP, real: HELP, more: [0; MORE], h: Heap::new((random(), random())), prog, msg: String::new(), site: 0, call, engine, prov: vec![], prov_stack: vec![], capture: None, buf: vec![], args: vec![], rng: random() | 1 });
        c.limit = 0.into(); c
    }
    /// Frees everything of the last run, whatever state it stopped in.
    pub fn reset(&mut self) { self.h.clear(); self.trap = 0; self.deep.set(false); self.msg.clear(); self.prov.iter_mut().for_each(|p| p.clear()); self.prov_stack.clear(); self.limits.clear(); self.op = None; self.parked = 0 }
    /// Whether a package that is working now may reach this host.
    pub fn host_ok(&self, service: &str, host: &str) -> Result<(), String> {
        let h = host.trim_end_matches('.').to_lowercase(); for i in &self.limits { let (s, l) = &self.prog().limits[*i as usize]; if s == service && !l.iter().any(|a| { let a = a.to_lowercase(); a == h || a.strip_prefix("*.").is_some_and(|d| h.strip_suffix(d).is_some_and(|r| r.ends_with('.'))) }) { return Err(format!("this package may use {service} only for {}, not for {host}", l.join(", "))) } } Ok(())
    }
    /// The same for a file. Links are followed first, so none leads out of the folder.
    pub fn file_ok(&self, file: &str) -> Result<(), String> {
        for i in &self.limits { let (s, l) = &self.prog().limits[*i as usize]; if s != "Fs" { continue }
            let real = |p: &std::path::Path| -> Option<std::path::PathBuf> { let p = std::path::absolute(p).ok()?; if p.components().any(|c| c == std::path::Component::ParentDir) && !p.exists() { return None } let (mut have, mut rest) = (p.as_path(), vec![]); loop { if let Ok(r) = have.canonicalize() { return Some(rest.iter().rev().fold(r, |a, b| a.join(b))) } rest.push(have.file_name()?.to_os_string()); have = have.parent()? } };
            let f = real(std::path::Path::new(file)); if !l.iter().any(|d| f.as_ref().is_some_and(|f| real(std::path::Path::new(d)).is_some_and(|d| f.starts_with(d)))) { return Err(format!("this package may use Fs only inside {}, not {file}", l.join(", "))) } } Ok(())
    }
    /// Pieces of memory still in use.
    pub fn leaked(&self) -> i64 { self.h.live() }
    /// Calls may use `size` bytes of stack from here on; a part stays free for the built-in functions.
    pub fn stack(&mut self, size: usize) { self.deepest(here() - size as u64 + (size as u64 / 8).min(1 << 20)) }
    pub fn deepest(&mut self, at: u64) { self.floor = at; self.limit.store(at, SeqCst); if self.poke.load(SeqCst) != 0 { self.limit.store(u64::MAX, SeqCst) } }

    /// How others stop this run.
    pub fn set_stop(&mut self, f: Arc<Stop>) { self.stop.leave(self); self.stop = f }
    pub fn stop_flag(&self) -> Arc<Stop> { self.stop.clone() }
    pub fn cancelled(&self) -> bool { self.stop.on() }
    fn deepest_native(&self) -> u64 { if self.native == 0 { self.floor } else { self.native_floor } }
    /// Who has to be woken when this task waits: the light task, or the bell of this thread.
    pub fn waker(&mut self) -> Waker { if self.waker.is_none() { let b = Arc::new(Bell::default()); self.bell = Some(b.clone()); let w = Waker::new(b); self.waker = Some(w.clone()); let s = self.stop.clone(); s.join(self, w) } self.waker.clone().unwrap() }
    /// Runs a built-in function; a task with a thread of its own waits right here.
    pub fn native(&mut self, f: F, a: &[u64]) -> u64 { loop { let r = f(self, a); if self.parked == 0 || self.native != 0 { if self.parked == 0 { self.after() } return r } self.parked = 0; if let Some(b) = &self.bell { b.clone().sleep() } } }
    pub fn after(&mut self) { if self.deep.get() { self.fail("the value is nested too deeply for this"); } if self.cancelled() { self.fail("cancelled"); } }
    pub fn prog(&self) -> &'static IProg { unsafe { &*self.prog } }

    pub fn pack(&self, v: u64) -> P { zurvan_core::pack(v, &|| self.low()) }
    pub fn write(&mut self, s: &str) { if let Some(c) = &mut self.capture { c.push_str(s) } else { self.buf.extend_from_slice(s.as_bytes()); if self.buf.len() > 1 << 15 || std::io::IsTerminal::is_terminal(&std::io::stdout()) { self.flush() } } }
    #[cfg(target_arch = "wasm32")] pub fn flush(&mut self) { if !self.buf.is_empty() { crate::web::print(&self.buf); self.buf.clear() } }
    #[cfg(not(target_arch = "wasm32"))] pub fn flush(&mut self) { let mut h = std::io::stdout().lock(); if h.write_all(&self.buf).and_then(|_| h.flush()).is_err() { std::process::exit(1) } self.buf.clear() }
    fn rand(&mut self) -> u64 { self.rng = self.rng.wrapping_add(0x9E3779B97F4A7C15); let mut z = self.rng; z = (z ^ z >> 30).wrapping_mul(0xBF58476D1CE4E5B9); z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB); z ^ z >> 31 }

    // ---- JSON
    pub fn to_json(&self, v: u64, t: u32) -> serde_json::Value {
        use serde_json::Value as J; if self.low() { return J::Null }
        match self.ty(t as u64) {
            RT::Unit | RT::Fn => J::Null, RT::Bool => J::Bool(v != 0), RT::Int(k) => if k.wide(v as i64) > i64::MAX as i128 { J::from(v) } else { J::from(v as i64) }, RT::F64 => J::from(f64::from_bits(v)), RT::Str => J::from(text(v)),
            RT::List(e) => J::Array(elems(v).map(|x| self.to_json(x, *e)).collect()), RT::Map(k, e) => { let s = matches!(self.ty(*k as u64), RT::Str); J::Object(pairs(v).map(|(k, x)| (if s { text(k).to_string() } else { (k as i64).to_string() }, self.to_json(x, *e))).collect()) },
            RT::Adt { name, st, vars } => { let (n, fs) = &vars[tag(v) as usize]; let one = |i: usize| self.to_json(fields(v)[i], fs[i].1);
                if name == "Bytes" { J::from(crate::native::b64(raw(fields(v)[0]))) } else if name == "Option" { if fs.is_empty() { J::Null } else { one(0) } } else if *st { J::Object(fs.iter().enumerate().filter(|(i, f)| !(fields(v)[*i] == 1 && matches!(self.ty(f.1 as u64), RT::Adt { name, .. } if name == "Option"))).map(|(i, f)| (f.0.clone(), one(i))).collect()) } else if fs.is_empty() { J::from(n.as_str()) } else { let x = if fs.len() == 1 { one(0) } else { J::Array((0..fs.len()).map(one).collect()) }; J::Object([(n.clone(), x)].into_iter().collect()) } }
        }
    }
    /// Builds a value of type `t`; the message names the exact field that does not match. Finished parts wait in `made`
    /// until something holds them, so that they can be freed when a later part is wrong.
    fn from_json(&mut self, j: &serde_json::Value, t: u32, at: &str, made: &mut Vec<u64>) -> Result<u64, String> { let n = made.len(); let v = self.build(j, t, at, made)?; made.truncate(n); if self.ty(t as u64).is_ref() { made.push(v) } Ok(v) }
    fn build(&mut self, j: &serde_json::Value, t: u32, at: &str, made: &mut Vec<u64>) -> Result<u64, String> {
        use serde_json::Value as J;
        let kind = match j { J::Null => "null", J::Bool(_) => "true/false", J::Number(_) => "a number", J::String(_) => "text", J::Array(_) => "a list", J::Object(_) => "an object" };
        let e = |w: &str| Err(format!("{}: expected {w}, found {kind}", if at.is_empty() { "JSON" } else { at }));
        let sub = |f: &str| if at.is_empty() { f.to_string() } else { format!("{at}.{f}") };
        Ok(match self.ty(t as u64) {
            RT::Unit => 0, RT::Bool => match j { J::Bool(b) => *b as u64, J::Number(n) if self.lenient && (n.as_i64() == Some(0) || n.as_i64() == Some(1)) => n.as_u64().unwrap(), _ => return e("true or false") }, RT::Str => match j { J::String(s) => self.str(s), _ => return e("text") }, RT::F64 => match j.as_f64().or_else(|| if self.lenient { j.as_str()?.parse().ok() } else { None }) { Some(f) => f.to_bits(), None => return e("a number") },
            RT::Int(k) => match j.as_i64().map(|x| x as i128).or(j.as_u64().map(|x| x as i128)) { Some(x) if k.fits(x) => x as i64 as u64, _ => return if j.is_number() { Err(format!("{}: {j} does not fit in {}", if at.is_empty() { "JSON" } else { at }, k.name())) } else { e("a whole number") } },
            RT::List(x) => { let J::Array(a) = j else { return e("a list") }; let mut l = vec![]; for (i, y) in a.iter().enumerate() { l.push(self.from_json(y, *x, &format!("{at}[{i}]"), made)?) } self.typed(*x as u64, &l) }
            RT::Map(k, x) => {
                let J::Object(a) = j else { return e("an object") }; let s = matches!(self.ty(*k as u64), RT::Str); let r = self.ty(*x as u64).is_ref(); let m = self.h.map(s, r, a.len()); made.push(m);
                for (n, y) in a { let v = self.from_json(y, *x, &sub(n), made)?; if r { made.pop(); } let k = if s { self.str(n) } else { match n.parse::<i64>() { Ok(i) => i as u64, Err(_) => { if r { self.release(v) } return Err(format!("{}: the key is not a whole number", sub(n))) } } }; if let Some(o) = self.h.map_put(m, k, v) { if r { self.release(o) } } if s { self.release(k) } } m
            }
            RT::Adt { name, st, vars } => {
                if self.prog().closed.contains(name) { return Err(format!("{}: `{name}` is closed, only its package makes one", if at.is_empty() { "JSON" } else { at })) }
                if name == "Bytes" { let Some(v) = j.as_str().and_then(crate::native::unb64) else { return e("base64 text") }; let s = self.bytes(&v); return Ok(self.rec(0, 1, &[s])) }
                if name == "Option" { return if j.is_null() { Ok(1) } else { let t = vars[1].1[0].1; let v = self.from_json(j, t, at, made)?; Ok(self.some(v, self.ty(t as u64).is_ref())) } }
                let null = J::Null; let (vi, fs, get): (usize, _, Vec<(String, &J)>) = if *st { let J::Object(a) = j else { return e("an object") }; (0, &vars[0].1, vars[0].1.iter().map(|f| (sub(&f.0), a.get(&f.0).unwrap_or(&null))).collect()) }
                else { let (n, x) = match j { J::String(s) => (s, None), J::Object(a) if a.len() == 1 => { let (k, v) = a.iter().next().unwrap(); (k, Some(v)) } _ => return e(name) }; let Some(i) = vars.iter().position(|v| &v.0 == n) else { return Err(format!("{}: {name} has no variant {n}", if at.is_empty() { "JSON" } else { at })) }; let fs = &vars[i].1;
                    if fs.len() == 1 { (i, fs, vec![(sub(n), x.unwrap_or(&null))]) } else { let a = x.and_then(|x| x.as_array()).map_or(vec![], |a| a.iter().collect()); if a.len() != fs.len() { return Err(format!("{}: {n} holds {} values", if at.is_empty() { "JSON" } else { at }, fs.len())) } (i, fs, a.into_iter().map(|x| (sub(n), x)).collect()) } };
                if fs.is_empty() && !*st { return Ok((vi as u64) << 1 | 1) }
                let mut mask = 0; let mut o = vec![]; for (i, ((p, x), f)) in get.iter().zip(fs).enumerate() { if x.is_null() && *st && !matches!(self.ty(f.1 as u64), RT::Adt { name, .. } if name == "Option") { return Err(format!("{p}: missing")) } if self.ty(f.1 as u64).is_ref() { mask |= 1 << i } o.push(self.from_json(x, f.1, p, made)?) } self.rec(vi as u32, mask, &o)
            }
            RT::Fn => return e("a function"),
        })
    }
    pub fn decode(&mut self, j: &serde_json::Value, t: u32) -> Result<u64, String> { let mut made = vec![]; let r = self.from_json(j, t, "", &mut made); if r.is_err() { made.into_iter().for_each(|v| self.release(v)) } r }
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
            RT::Str => { let n = tape.next() % 9; let s = (0..n).map(|_| { let c = tape.next(); match c & 7 { 0..=4 => (b'a' + (c >> 3) as u8 % 26) as char, 5 => [' ', '\n', '"', '0', '9', '{'][(c >> 3) as usize % 6], 6 => ['س', 'ل', 'ا', 'م', 'é', '中'][(c >> 3) as usize % 6], _ => char::from_u32((c >> 3) as u32 % 0x11_0000).unwrap_or('🐉') } }).collect::<String>(); self.str(&s) }
            RT::List(e) => { let n = if depth > 3 { 0 } else { tape.next() % 9 }; let l: Vec<u64> = (0..n).map(|_| self.gen_value(*e, None, tape, depth + 1)).collect(); self.typed(*e as u64, &l) }
            RT::Map(k, e) => { let n = if depth > 3 { 0 } else { tape.next() % 6 }; let s = matches!(self.ty(*k as u64), RT::Str); let r = self.ty(*e as u64).is_ref(); let m = self.h.map(s, r, 0); for _ in 0..n { let a = self.gen_value(*k, None, tape, depth + 1); let v = self.gen_value(*e, None, tape, depth + 1); if let Some(o) = self.h.map_put(m, a, v) { if r { self.release(o) } } if s { self.release(a) } } m }
            RT::Adt { st, vars, .. } => { let vi = if vars.len() == 1 { 0 } else { let n = tape.next() as usize; if depth > 4 { vars.iter().position(|v| v.1.is_empty()).unwrap_or(n % vars.len()) } else { n % vars.len() } }; let fs = &vars[vi].1; if fs.is_empty() && !*st { return (vi as u64) << 1 | 1 } let mut m = 0; let v: Vec<u64> = fs.iter().enumerate().map(|(i, f)| { if self.ty(f.1 as u64).is_ref() { m |= 1 << i } self.gen_value(f.1, None, tape, depth + 1) }).collect(); self.rec(vi as u32, m, &v) }
        }
    }
}
pub struct Tape { pub v: Vec<u64>, pub i: usize, pub rng: u64 }
impl Tape { pub fn next(&mut self) -> u64 { if self.i == self.v.len() { self.rng ^= self.rng << 13; self.rng ^= self.rng >> 7; self.rng ^= self.rng << 17; self.v.push(if self.i < 4096 { self.rng >> 1 } else { 0 }) } self.i += 1; self.v[self.i - 1] } }

pub type F = fn(&mut Ctx, &[u64]) -> u64;
pub fn id(n: &str) -> u16 { TABLE.iter().position(|x| x.0 == n).unwrap_or_else(|| panic!("no built-in function `{n}`")) as u16 }
pub fn io<T>(r: std::io::Result<T>, p: &str) -> Result<T, String> { r.map_err(|e| format!("{p}: {}", match e.kind() { std::io::ErrorKind::NotFound => "not found".into(), std::io::ErrorKind::PermissionDenied => "permission denied".into(), _ => e.to_string() })) }
macro_rules! math { ($($n:literal $f:expr),*) => { &[$(($n, |_, a| { let g: fn(f64) -> f64 = $f; g(f(a[0])).to_bits() })),*] } }
const MATH: &[(&str, F)] = math!["f64.sqrt" f64::sqrt, "f64.floor" f64::floor, "f64.ceil" f64::ceil, "f64.round" f64::round, "f64.sin" f64::sin, "f64.cos" f64::cos, "f64.tan" f64::tan, "f64.exp" f64::exp, "f64.ln" f64::ln, "f64.asin" f64::asin, "f64.acos" f64::acos, "f64.atan" f64::atan, "f64.tanh" f64::tanh, "f64.log2" f64::log2];

pub static TABLE: std::sync::LazyLock<Vec<(&'static str, F)>> = std::sync::LazyLock::new(|| { #[cfg(all(not(feature = "full"), not(target_arch = "wasm32")))] { let have = [PURE, BASE, MATH, crate::task::TABLE, crate::native::TABLE, crate::os::TABLE].concat(); NAMES.lines().map(|n| have.iter().find(|h| h.0 == n).copied().unwrap_or((n, |c: &mut Ctx, _: &[u64]| c.fail("this needs the full runtime")))).collect() }
    #[cfg(all(feature = "full", not(target_arch = "wasm32")))] { [PURE, BASE, MATH, crate::svc::TABLE, crate::net::TABLE, crate::live::TABLE, crate::task::TABLE, crate::native::TABLE, crate::os::TABLE, crate::page::TABLE, crate::chain::TABLE].concat() } #[cfg(target_arch = "wasm32")] { let mut t = [PURE, BASE, MATH, crate::native::TABLE, crate::web::TABLE].concat(); let regex: &[&str] = if cfg!(feature = "patterns") { &[] } else { &["Regex.test", "Regex.first", "Regex.all", "Regex.replace", "Regex.split"] }; t.extend(AWAY.iter().chain(regex).map(|n| (*n, (|c: &mut Ctx, _: &[u64]| c.fail("this needs a computer, not a page")) as F))); t } });
/// The names of everything built in, in their order. Machine code calls by number, so the small runtime must have the same ones.
pub const NAMES: &str = include_str!("names.txt");
/// Has the small runtime this one? The rest of the names comes with the full one.
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] pub fn is_small(n: &str) -> bool { !n.starts_with("Regex.") && !n.starts_with("Secret.") && !n.starts_with("Password.") && [PURE, BASE, MATH, crate::task::TABLE, crate::native::TABLE, crate::os::TABLE].iter().any(|t| t.iter().any(|x| x.0 == n)) }
#[cfg(all(test, feature = "full"))] mod names { #[test] fn the_list_of_names_is_new() { let have: String = super::TABLE.iter().map(|t| format!("{}\n", t.0)).collect(); if have != super::NAMES.replace('\r', "") { std::fs::write(concat!(env!("CARGO_MANIFEST_DIR"), "/src/names.txt"), have).unwrap(); panic!("src/names.txt was old and is written again; build once more") } } }
/// What only a computer has. The compiler in a page knows the names, the runtime of a page says that they do not work there.
pub const AWAY: &[&str] = &["Tcp.open", "Tcp.secure", "Tcp.send", "Tcp.receive", "Tcp.close", "Http.send", "Ai.chat", "Ai.live", "Db.run", "Db.change", "Db.kind", "test_db_", "test_run_", "test_change_", "serve", "live_", "Topic.join", "Topic.send", "spawn", "Task.wait", "Task.cancel", "race", "within", "channel", "Channel.send", "Channel.receive", "Channel.close", "Channel.select", "Os.mount", "Os.load_driver", "Os.network", "Os.power_off", "Os.restart", "keccak_", "ripemd_", "hmac512_", "stretch512_", "secp_public_", "secp_sign_", "secp_recover_", "secp_add_", "ed_public_", "ed_sign_", "ed_ok_", "words_bip39_"];
use base::PURE; use base::f;
const BASE: &[(&str, F)] = &[
    ("f64.pow", |_, a| f(a[0]).powf(f(a[1])).to_bits()),
    ("Json.encode", |c, a| { let j = c.to_json(a[0], a[1] as u32); c.str(&j.to_string()) }), ("Json.pretty", |c, a| { let j = c.to_json(a[0], a[1] as u32); c.str(&serde_json::to_string_pretty(&j).unwrap()) }),
    ("Json.decode", |c, a| { let r = serde_json::from_str(text(a[0])).map_err(|e| format!("not valid JSON: {e}")).and_then(|j| c.decode(&j, a[1] as u32)); let f = c.ty(a[1]).is_ref(); c.res(r, |_, v| (v, f)) }),
    ("rows_", |c, a| { c.lenient = true; let r = serde_json::from_str(text(a[0])).map_err(|e| e.to_string()).and_then(|j| c.decode(&j, a[1] as u32)); c.lenient = false; let f = c.ty(a[1]).is_ref(); c.res(r, |_, v| (v, f)) }),
    ("Json.schema", |c, a| { let j = c.schema(a[1] as u32); c.str(&j.to_string()) }),
    ("Clock.now_ms", |_, _| host::now_ms()), 
    #[cfg(not(target_arch = "wasm32"))] ("Clock.sleep_ms", |c, a| { let ms = (a[0] as i64).max(0) as u64; c.waiting(|c| { let end = std::time::Instant::now() + std::time::Duration::from_millis(ms); let w = c.waker(); crate::sched::alarm(&w, end); end }, |_, end| if std::time::Instant::now() >= *end { Some(0) } else { None }) }),
    ("Random.int", |c, a| { let (x, y) = (a[0] as i64 as i128, a[1] as i64 as i128); if y < x { return c.fail("Random.int: the end is before the start") } (x + (c.rand() as i128) % (y - x + 1)) as i64 as u64 }), ("Random.float", |c, _| ((c.rand() >> 11) as f64 / (1u64 << 53) as f64).to_bits()),
    ("Env.get", |c, a| match std::env::var(text(a[0])) { Ok(v) => { let s = c.str(&v); c.some(s, true) } Err(_) => 1 }), ("Env.args", |c, _| { let a = c.args.clone(); c.strs(a.into_iter()) }),
    ("Console.read_line", |c, _| { c.flush(); fn line() -> Option<String> { let mut s = String::new(); match std::io::stdin().read_line(&mut s) { Ok(n) if n > 0 => Some(s.trim_end_matches(['\n', '\r']).to_string()), _ => None } } fn give(c: &mut Ctx, l: Option<String>) -> u64 { match l { Some(l) => { let s = c.str(&l); c.some(s, true) } None => 1 } }
        #[cfg(target_arch = "wasm32")] { let l = line(); give(c, l) } #[cfg(not(target_arch = "wasm32"))] { c.away(line, give) } }),
    ("Fs.read", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::read(p), p).and_then(|b| String::from_utf8(b).map_err(|_| format!("{p}: not a text file"))); c.res(r, |c, s| (c.str(&s), true)) }),
    ("Fs.write", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::write(p, text(a[1])), p); c.res(r, |_, _| (0, false)) }), ("Fs.append", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::OpenOptions::new().append(true).create(true).open(p).and_then(|mut f| f.write_all(text(a[1]).as_bytes())), p); c.res(r, |_, _| (0, false)) }),
    ("Fs.exists", |c, a| (c.file_ok(text(a[0])).is_ok() && std::path::Path::new(text(a[0])).exists()) as u64), ("Fs.remove", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::remove_file(p), p); c.res(r, |_, _| (0, false)) }), ("Fs.make_dir", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::create_dir_all(p), p); c.res(r, |_, _| (0, false)) }),
    ("Fs.list", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::read_dir(p).and_then(|d| d.map(|e| e.map(|e| e.file_name().to_string_lossy().into_owned())).collect::<Result<Vec<_>, _>>()), p); c.res(r, |c, mut v| { v.sort(); (c.strs(v.into_iter()), true) }) }),
];

