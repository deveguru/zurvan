//! The smallest runtime. It asks Linux itself for memory and writes to it directly: no C library, no Rust standard library, no
//! threads. `zurvan build` takes it for programs that use nothing but what `base.rs` has, and puts their machine code and their
//! data into two more segments of the file, so that Linux itself lays everything in place and nothing is read at the start.
#![no_std]
#![no_main]
#![allow(suspicious_runtime_symbol_definitions)]
extern crate alloc;
mod sys;
#[path = "../../zurvan/src/rt/base.rs"] pub mod base;
use alloc::{format, string::String, vec::Vec};
use core::{cell::Cell, mem::offset_of, sync::atomic::{AtomicU8, AtomicU64, Ordering::Relaxed}};
use zurvan_core::{Fixed, Heap, IK, Page, RT, fields, heap, tag, text};

#[derive(Clone, Copy, PartialEq)] pub enum NK { I(IK), F }
pub type F = fn(&mut Ctx, &[u64]) -> u64;
pub struct Prog { pub types: Vec<RT>, pub sites: Vec<&'static str>, pub ops: Vec<&'static str>, pub error_ty: u32 }
const HELPS: usize = 10; const MORE: usize = 64;
/// The first fields are read by machine code and stand where the full runtime has them; `zurvan build` compares the places.
#[repr(C)] pub struct Ctx {
    trap: u64, limit: AtomicU64, table: *const *const u8, out: [u64; 8], strs: *const u64, poke: AtomicU8, avx: u8, native: u64, sp: u64, parked: u64, go: [u64; 7], entry: *const u8, result: u64,
    help: [*const (); HELPS], real: [*const (); HELPS], more: [u64; MORE], pub h: Heap, prog: *const Prog, msg: String, site: u32,
    pub prov: Vec<Vec<u64>>, pub prov_stack: Vec<usize>, pub limits: Vec<u32>, buf: Vec<u8>, pub args: Vec<&'static str>, rng: u64, deep: Cell<bool>, scratch: String, floor: u64, terminal: bool, map: &'static [u8],
}
impl Ctx {
    pub fn prog(&self) -> &'static Prog { unsafe { &*self.prog } }
    fn deepest_native(&self) -> u64 { self.floor }
    fn write(&mut self, s: &str) { self.buf.extend_from_slice(s.as_bytes()); if self.terminal || self.buf.len() > 1 << 15 { self.flush() } }
    fn flush(&mut self) { if !sys::write(1, &self.buf) { sys::exit(1) } self.buf.clear() }
    fn rand(&mut self) -> u64 { self.rng = self.rng.wrapping_add(0x9E3779B97F4A7C15); let mut z = self.rng; z = (z ^ z >> 30).wrapping_mul(0xBF58476D1CE4E5B9); z = (z ^ z >> 27).wrapping_mul(0x94D049BB133111EB); z ^ z >> 31 }
}
fn f(v: u64) -> f64 { f64::from_bits(v) }
const MORE_: &[(&str, F)] = &[
    ("f64.fixed", |c, a| { let s = format!("{:.*}", (a[1] as i64).clamp(0, 30) as usize, f(a[0])); c.str(&s) }),
    ("Clock.now_ms", |_, _| sys::now_ms()),
    ("Random.int", |c, a| { let (x, y) = (a[0] as i64 as i128, a[1] as i64 as i128); if y < x { return c.fail("Random.int: the end is before the start") } (x + (c.rand() as i128) % (y - x + 1)) as i64 as u64 }), ("Random.float", |c, _| ((c.rand() >> 11) as f64 / (1u64 << 53) as f64).to_bits()),
    ("Env.args", |c, _| { let a = c.args.clone(); let l = a.iter().map(|s| c.str(s)).collect(); c.list(true, l) }),
];
fn table(i: usize) -> F { if i < base::PURE.len() { base::PURE[i].1 } else { MORE_[i - base::PURE.len()].1 } }

// ---- what machine code calls
fn args<'a>(a: *const u64, n: u64) -> &'a [u64] { if n == 0 { &[] } else { unsafe { core::slice::from_raw_parts(a, n as usize) } } }
extern "sysv64" fn h_rt(c: &mut Ctx, f: u64, a: *const u64, n: u64, s: u64) -> u64 { c.site = s as u32; let r = table(c.map[f as usize] as usize)(c, args(a, n)); if c.deep.get() { c.fail("the value is nested too deeply for this"); } r }
extern "sysv64" fn h_join(c: &mut Ctx, a: *const u64, n: u64, s: u64) -> u64 { c.site = s as u32; let r = base::concat(c, args(a, n)); if c.deep.get() { c.fail("the value is nested too deeply for this"); } r }
extern "sysv64" fn h_add(c: &mut Ctx, a: *const u64, n: u64, s: u64) -> u64 { c.site = s as u32; base::map_add(c, args(a, n)) }
extern "sysv64" fn h_poke(c: &mut Ctx, deep: u64) { if deep != 0 { c.fail("too many nested calls (does a function call itself without end?)"); } }
extern "sysv64" fn h_new(c: &mut Ctx, tag: u64, mask: u64, a: *const u64, n: u64) -> u64 { c.rec(tag as u32, mask, args(a, n)) }
extern "sysv64" fn h_end(c: &mut Ctx, v: u64) { c.h.end(v) }
extern "sysv64" fn h_uniq(c: &mut Ctx, v: u64) -> u64 { c.h.uniq(v) }
extern "sysv64" fn h_push(c: &mut Ctx, l: u64, v: u64) { c.h.push(l, v) }
extern "sysv64" fn h_rem(_: &mut Ctx, a: u64, b: u64) -> u64 { (f(a) % f(b)).to_bits() }
extern "sysv64" fn h_trap(c: &mut Ctx, why: u64, x: u64, y: u64, k: u64, s: u64) {
    let nk = |k: u64| if k == 8 { NK::F } else { NK::I(IK::ALL[k as usize].0) }; c.site = s as u32;
    match why { 0 => { base::out_of_range(c, x, y as usize); } 1 => { c.fail(base::overflow(IK::ALL[k as usize].0)); } 2 => { c.fail("division by zero"); } _ => { let m = base::conv(nk(k >> 8), nk(k & 255), x).err().unwrap_or("conversion error".into()); c.fail(m); } }
}

// ---- what `zurvan build` reads in this file: a mark, the places inside `Ctx`, and the names that are here
const PLACES: usize = 19; const NAMES: usize = 1400;
/// `data`: where the data of the program is; `zurvan build` writes it into the file.
#[repr(C)] struct Label { mark: [u8; 16], data: u64, places: [i32; PLACES], names: [u8; NAMES] }
const fn label() -> Label {
    let mut n = [0u8; NAMES]; let mut at = 0; let mut t = 0;
    while t < 2 { let l = if t == 0 { base::PURE } else { MORE_ }; let mut i = 0; while i < l.len() { let s = l[i].0.as_bytes(); let mut k = 0; while k < s.len() { n[at] = s[k]; at += 1; k += 1 } n[at] = b'\n'; at += 1; i += 1 } t += 1 }
    macro_rules! o { ($($f:ident)*) => { [$(offset_of!(Ctx, $f) as i32),*, (offset_of!(Ctx, h) + offset_of!(Heap, now)) as i32, offset_of!(Page, free) as i32, offset_of!(Page, used) as i32, offset_of!(Ctx, help) as i32, offset_of!(Ctx, more) as i32, offset_of!(Ctx, avx) as i32] } }
    Label { mark: *b"ZURVAN-MICRO-001", data: 0, places: o!(trap limit table out strs poke native sp parked go entry result real), names: n }
}
#[used] static LABEL: Label = label();

// ---- the start
struct Reader(&'static [u8]);
impl Reader {
    fn n(&mut self) -> usize { let (a, b) = self.0.split_at(4); self.0 = b; u32::from_le_bytes(a.try_into().unwrap()) as usize }
    fn bytes(&mut self, n: usize) -> &'static [u8] { let (a, b) = self.0.split_at(n); self.0 = b; a }
    fn s(&mut self) -> &'static str { let n = self.n(); unsafe { core::str::from_utf8_unchecked(self.bytes(n)) } }
    fn all<T>(&mut self, mut f: impl FnMut(&mut Reader) -> T) -> Vec<T> { let n = self.n(); (0..n).map(|_| f(self)).collect() }
    fn ty(&mut self) -> RT { match self.n() { 0 => RT::Unit, 1 => RT::Bool, 2 => RT::Int(IK::ALL[self.n()].0), 3 => RT::F64, 4 => RT::Str, 5 => RT::List(self.n() as u32), 6 => RT::Map(self.n() as u32, self.n() as u32), 7 => RT::Adt { name: self.s().into(), st: self.n() != 0, vars: self.all(|r| (r.s().into(), r.all(|r| (r.s().into(), r.n() as u32)))) }, _ => RT::Fn } }
}
/// A size, then: the number of functions, where `main` starts, the way in, the ways out, and where every function starts.
extern "C" fn start(sp: *const usize) -> ! {
    let head = unsafe { (&raw const LABEL.data).read_volatile() } as *const u64; let (nf, main, enter) = unsafe { (*head.add(1) as usize, *head.add(2) as *const u8, *head.add(3)) }; let mut r = Reader(unsafe { core::slice::from_raw_parts(head.add(4 + HELPS + nf) as *const u8, *head as usize - (4 + HELPS + nf) * 8) });
    let map_len = r.n(); let map = r.bytes(map_len); let strs = Fixed::new(r.all(|r| r.s()).into_iter()); let prog = Prog { types: r.all(|r| r.ty()), sites: r.all(|r| r.s()), ops: r.all(|r| r.s()), error_ty: r.n() as u32 };
    let argc = unsafe { *sp }; let args = (1..argc).map(|i| unsafe { core::ffi::CStr::from_ptr(*sp.add(1 + i) as *const _).to_str().unwrap_or("") }).collect(); let mut seed = [0u64; 3]; sys::random(&mut seed);
    let help = [h_rt as *const (), h_new as *const (), h_end as *const (), h_uniq as *const (), h_push as *const (), h_trap as *const (), h_rem as *const (), h_poke as *const (), h_join as *const (), h_add as *const ()]; let mut ways = [core::ptr::null(); HELPS]; for (i, w) in ways.iter_mut().enumerate() { *w = unsafe { *head.add(4 + i) } as *const () }
    let mut c = Ctx { trap: 0, limit: AtomicU64::new(0), table: unsafe { head.add(4 + HELPS) } as *const *const u8, out: [0; 8], strs: strs.all.as_ptr(), poke: AtomicU8::new(0), avx: sys::avx(), native: 0, sp: 0, parked: 0, go: [0; 7], entry: core::ptr::null(), result: 0, help: ways, real: help, more: [0; MORE], h: Heap::new((seed[0], seed[1])), prog: &prog, msg: String::new(), site: 0, prov: Vec::new(), prov_stack: Vec::new(), limits: Vec::new(), buf: Vec::new(), args, rng: seed[2] | 1, deep: Cell::new(false), scratch: String::new(), floor: sys::stack_floor(), terminal: sys::is_terminal(), map };
    c.limit.store(c.floor, Relaxed); let none = [0u64; 7]; let go: extern "sysv64" fn(*mut Ctx, *const u8, *const u64) -> u64 = unsafe { core::mem::transmute(enter as usize) }; let v = go(&mut c, main, none.as_ptr()); c.flush();
    let mut code = 0; if c.trap != 0 { let m = format!("stopped at {}: {}\n", c.place(), c.msg); sys::write(2, m.as_bytes()); code = 101 } else if heap(v) && tag(v) == 1 { let mut s = String::from("error: "); let (e, t) = (fields(v)[0], prog.error_ty); c.show(&mut s, e, t, true); s.push('\n'); sys::write(2, s.as_bytes()); code = 1 }
    let _ = text; sys::exit(code)
}
