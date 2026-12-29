//! The code generator: register code to x86-64 machine code, all by ourselves. The result does not depend on where it is
//! loaded or on the system: Windows and Linux run exactly the same bytes, so a program can be built for both anywhere.
//!
//! Every register of a function gets a list of the places where it is needed; the busiest ones choose a machine register
//! first, the others live on the stack. What rarely happens (mistakes, an empty page, a last owner) stands behind the
//! function and saves the machine registers itself, so a loop without real calls keeps everything in registers.
use crate::{ast::Op, ir::*, opt::{Shape, live_in, without}, rt::*, vm};
use std::collections::HashMap;
use zurvan_core::{O_CAP, O_FIELDS, O_LEN, O_PTR, O_TAG, class, ek, rec_head, rec_size, width};

/// Machine code, where every function starts in it (`NONE` for functions that nobody calls), and the way in from outside.
#[derive(Clone, Default)] pub struct Code { pub bytes: Vec<u8>, pub at: Vec<u32>, /** the way in, into a light task, its first step, and the ways to the built-in functions */ pub ways: Vec<u32> }
pub use crate::opt::NONE;
// what machine code calls, by its place in `Ctx::help`
const H_RT: usize = 0; const H_NEW: usize = 1; const H_END: usize = 2; const H_UNIQ: usize = 3; const H_PUSH: usize = 4; const H_TRAP: usize = 5; const H_REM: usize = 6; const H_POKE: usize = 7; const H_JOIN: usize = 8; const H_ADD: usize = 9;
pub const W_ENTER: usize = 0; pub const W_RESUME: usize = 1; pub const W_START: usize = 2; pub const W_HELP: usize = 3;
pub const HELP: [*const (); HELPS] = [h_rt as *const (), h_new as *const (), h_end as *const (), h_uniq as *const (), h_push as *const (), h_trap as *const (), h_rem as *const (), h_poke as *const (), h_join as *const (), h_add as *const ()];
fn args<'a>(a: *const u64, n: u64) -> &'a [u64] { if n == 0 { &[] } else { unsafe { std::slice::from_raw_parts(a, n as usize) } } }
extern "sysv64" fn h_rt(c: &mut Ctx, f: u64, a: *const u64, n: u64, s: u64) -> u64 { c.site = s as u32; c.native(TABLE[f as usize].1, args(a, n)) }
extern "sysv64" fn h_join(c: &mut Ctx, a: *const u64, n: u64, s: u64) -> u64 { c.site = s as u32; let r = crate::rt::base::concat(c, args(a, n)); c.after(); r }
extern "sysv64" fn h_add(c: &mut Ctx, a: *const u64, n: u64, s: u64) -> u64 { c.site = s as u32; crate::rt::base::map_add(c, args(a, n)) }
/// The two built-in functions that have a way of their own.
static DIRECT: std::sync::LazyLock<[(u16, usize); 2]> = std::sync::LazyLock::new(|| [(crate::rt::id("%concat"), H_JOIN), (crate::rt::id("%map_add"), H_ADD)]);
/// Somebody poked, or (`deep`) the stack is used up.
extern "sysv64" fn h_poke(c: &mut Ctx, deep: u64) {
    use std::sync::atomic::Ordering::SeqCst; if c.poke.swap(0, SeqCst) != 0 { let at = c.floor; c.deepest(at); if c.cancelled() { c.fail("cancelled"); } else if c.native != 0 { c.parked = crate::wait::ROOM } return }
    // the limit was closed by a poke that has been answered already
    if c.limit.load(SeqCst) == u64::MAX { let at = c.floor; c.deepest(at); return } if deep == 0 { return } let s = c.stack as *const crate::stacks::Stack; if !s.is_null() && unsafe { (*s).more() } { let at = unsafe { (*s).limit() }; c.deepest(at) } else { c.fail(TOO_DEEP); }
}
extern "sysv64" fn h_new(c: &mut Ctx, tag: u64, mask: u64, a: *const u64, n: u64) -> u64 { c.rec(tag as u32, mask, args(a, n)) }
extern "sysv64" fn h_end(c: &mut Ctx, v: u64) { c.h.end(v) }
extern "sysv64" fn h_uniq(c: &mut Ctx, v: u64) -> u64 { c.h.uniq(v) }
extern "sysv64" fn h_push(c: &mut Ctx, l: u64, v: u64) { c.h.push(l, v) }
extern "sysv64" fn h_rem(_: &mut Ctx, a: u64, b: u64) -> u64 { (f64::from_bits(a) % f64::from_bits(b)).to_bits() }
const T_RANGE: u32 = 0; const T_OVER: u32 = 1; const T_ZERO: u32 = 2; const T_CONV: u32 = 3; 
extern "sysv64" fn h_trap(c: &mut Ctx, why: u64, x: u64, y: u64, k: u64, s: u64) {
    let nk = |k: u64| if k == 8 { NK::F } else { NK::I(IK::ALL[k as usize].0) }; c.site = s as u32;
    match why as u32 { T_RANGE => { vm::out_of_range(c, x, y as usize); } T_OVER => { c.fail(vm::overflow(IK::ALL[k as usize].0)); } T_ZERO => { c.fail("division by zero"); } _ => { let m = vm::conv(nk(k >> 8), nk(k & 255), x).err().unwrap_or("conversion error".into()); c.fail(m); } }
}
fn kn(k: NK) -> i64 { match k { NK::F => 8, NK::I(k) => IK::ALL.iter().position(|x| x.0 == k).unwrap() as i64 } }

const AX: u8 = 0; const CX: u8 = 1; const DX: u8 = 2; const BX: u8 = 3; const SP: u8 = 4; const BP: u8 = 5; const SI: u8 = 6; const DI: u8 = 7; const CTX: u8 = 15;
/// AX, CX and the last two XMM registers are for short work inside one instruction. R15 is always the task.
const X14: u8 = 14; const X15: u8 = 15;
const PASS: [u8; 7] = [DI, SI, DX, 8, 9, 10, 11];
/// Registers that a call may change, and those that it keeps.
const LOSE: [u8; 7] = [SI, DI, 8, 9, 10, 11, DX]; const KEEP: [u8; 5] = [BX, BP, 12, 13, 14];

#[derive(Clone, Copy, PartialEq, Debug)] enum L { R(u8), X(u8), S(u32), K(i64), /** both numbers of a pair, and a pair of the same known number */ Y(u8), KK(i64) }
#[derive(Clone, Copy)] enum M { R(u8), B(u8, i32), I(u8, u8, u8, i32), Pool(u32), /** 16 bytes */ Pool2(u32) }
// conditions as the machine numbers them
const O: u8 = 0; const B: u8 = 2; const AE: u8 = 3; const E: u8 = 4; const NE: u8 = 5; const BE: u8 = 6; const A: u8 = 7; const P: u8 = 10; const NP: u8 = 11; const LT: u8 = 12; const GE: u8 = 13; const LE: u8 = 14; const GT: u8 = 15;
/// Two conditions of decimal numbers need two flags: equal (and no NaN), and its opposite.
#[derive(Clone, Copy)] enum C { One(u8), EqF, NeF }

struct Asm { b: Vec<u8>, labels: Vec<usize>, fix: Vec<(usize, u32)>, calls: Vec<(usize, u32)>, pool: Vec<u64>, pfix: Vec<(usize, u32)>, pool2: Vec<u64>, pfix2: Vec<(usize, u32)>, tables: Vec<(usize, usize, u32)> }
impl Asm {
    /// Fills up with as few instructions as possible, because they are run.
    fn align(&mut self, to: usize) {
        const NOP: [&[u8]; 9] = [&[0x90], &[0x66, 0x90], &[0x0F, 0x1F, 0], &[0x0F, 0x1F, 0x40, 0], &[0x0F, 0x1F, 0x44, 0, 0], &[0x66, 0x0F, 0x1F, 0x44, 0, 0], &[0x0F, 0x1F, 0x80, 0, 0, 0, 0], &[0x0F, 0x1F, 0x84, 0, 0, 0, 0, 0], &[0x66, 0x0F, 0x1F, 0x84, 0, 0, 0, 0, 0]];
        let mut n = self.b.len().next_multiple_of(to) - self.b.len(); while n > 0 { let k = n.min(9); self.b.extend(NOP[k - 1]); n -= k }
    }
    fn label(&mut self) -> u32 { self.labels.push(usize::MAX); self.labels.len() as u32 - 1 }
    fn here(&mut self, l: u32) { self.labels[l as usize] = self.b.len() }
    fn i32(&mut self, v: i32) { self.b.extend(v.to_le_bytes()) }
    /// prefix, REX, code, ModRM and what follows it
    fn op(&mut self, pre: u8, w: bool, code: &[u8], reg: u8, m: M, byte: bool) {
        if pre != 0 { self.b.push(pre) } let (x, bb) = match m { M::R(r) => (0, r), M::B(b, _) => (0, b), M::I(b, i, _, _) => (i, b), M::Pool(_) | M::Pool2(_) => (0, 0) };
        let rex = (w as u8) << 3 | (reg >> 3) << 2 | (x >> 3) << 1 | bb >> 3; if rex != 0 || byte && (reg >= 4 || matches!(m, M::R(r) if r >= 4)) { self.b.push(0x40 | rex) } self.b.extend(code); let g = (reg & 7) << 3;
        let disp = |d: i32, b: u8| if d == 0 && b & 7 != 5 { 0u8 } else if d as i8 as i32 == d { 1 } else { 2 };
        match m {
            M::R(r) => self.b.push(0xC0 | g | r & 7), M::Pool(k) => { self.b.push(g | 5); self.pfix.push((self.b.len(), k)); self.i32(0) } M::Pool2(k) => { self.b.push(g | 5); self.pfix2.push((self.b.len(), k)); self.i32(0) }
            M::B(b, d) => { let k = disp(d, b); self.b.push(k << 6 | g | b & 7); if b & 7 == 4 { self.b.push(0x24) } if k == 1 { self.b.push(d as u8) } else if k == 2 { self.i32(d) } }
            M::I(b, i, s, d) => { let k = disp(d, b); self.b.push(k << 6 | g | 4); self.b.push(s << 6 | (i & 7) << 3 | b & 7); if k == 1 { self.b.push(d as u8) } else if k == 2 { self.i32(d) } }
        }
    }
    fn q(&mut self, code: u8, reg: u8, m: M) { self.op(0, true, &[code], reg, m, false) }
    fn mov(&mut self, d: u8, s: u8) { if d != s { self.q(0x8B, d, M::R(s)) } }
    fn load(&mut self, d: u8, m: M) { self.q(0x8B, d, m) }
    fn store(&mut self, s: u8, m: M) { self.q(0x89, s, m) }
    fn imm(&mut self, d: u8, v: i64) { if v == 0 { self.op(0, false, &[0x31], d, M::R(d), false) } else if v as u32 as i64 == v { if d >= 8 { self.b.push(0x41) } self.b.push(0xB8 | d & 7); self.i32(v as i32) } else if v as i32 as i64 == v { self.q(0xC7, 0, M::R(d)); self.i32(v as i32) } else { self.b.extend([0x48 | d >> 3, 0xB8 | d & 7]); self.b.extend(v.to_le_bytes()) } }
    /// The same without touching the flags.
    fn imm_quiet(&mut self, d: u8, v: i64) { if v == 0 { if d >= 8 { self.b.push(0x41) } self.b.push(0xB8 | d & 7); self.i32(0) } else { self.imm(d, v) } }
    /// add 0, or 1, and 4, sub 5, xor 6, cmp 7
    fn alu_i(&mut self, k: u8, w: bool, m: M, v: i32) { if v as i8 as i32 == v { self.op(0, w, &[0x83], k, m, false); self.b.push(v as u8) } else { self.op(0, w, &[0x81], k, m, false); self.i32(v) } }
    fn alu(&mut self, k: u8, w: bool, d: u8, m: M) { self.op(0, w, &[k << 3 | 3], d, m, false) }
    fn test(&mut self, a: u8) { self.q(0x85, a, M::R(a)) }
    fn jmp(&mut self, l: u32) { self.b.push(0xE9); self.fix.push((self.b.len(), l)); self.i32(0) }
    fn jc(&mut self, c: u8, l: u32) { self.b.extend([0x0F, 0x80 | c]); self.fix.push((self.b.len(), l)); self.i32(0) }
    fn help(&mut self, h: usize) { self.op(0, false, &[0xFF], 2, M::B(CTX, C_HELP + 8 * h as i32), false) }
    fn sse(&mut self, pre: u8, code: u8, d: u8, m: M) { self.op(pre, false, &[0x0F, code], d, m, false) }
    /// The same work on four numbers at once, with a second source `v` (15 stands for none).
    fn vex(&mut self, map: u8, code: u8, d: u8, v: u8, m: M) {
        let at = self.b.len(); self.op(0, false, &[code], d, m, false); let rex = if self.b[at] & 0xF0 == 0x40 { self.b.remove(at) } else { 0 }; let one = |k: u8| (!(rex >> k) & 1) << (5 + k); self.b.splice(at..at, [0xC4, one(2) | one(1) | one(0) | map, (!v & 15) << 3 | 5]);
    }
    fn fmov(&mut self, d: u8, s: u8) { if d != s { self.sse(0, 0x28, d, M::R(s)) } }
    fn to_x(&mut self, d: u8, s: u8) { self.op(0x66, true, &[0x0F, 0x6E], d, M::R(s), false) }
    fn from_x(&mut self, d: u8, s: u8) { self.op(0x66, true, &[0x0F, 0x7E], s, M::R(d), false) }
    fn lit(&mut self, v: i64) -> M { let v = v as u64; let i = self.pool.iter().position(|x| *x == v).unwrap_or_else(|| { self.pool.push(v); self.pool.len() - 1 }); M::Pool(i as u32) }
    fn lit2(&mut self, v: i64) -> M { let v = v as u64; let i = self.pool2.iter().position(|x| *x == v).unwrap_or_else(|| { self.pool2.push(v); self.pool2.len() - 1 }); M::Pool2(i as u32) }
}

/// All functions that `keep` names.
pub fn compile(p: &IProg, keep: &[bool]) -> Result<Code, String> {
    let mut a = Asm { b: vec![], labels: vec![], fix: vec![], calls: vec![], pool: vec![], pfix: vec![], pool2: vec![], pfix2: vec![], tables: vec![] };
    // the way in: (task, function, arguments) as every system-V function gets them
    for r in [BX, BP, 12, 13, 14, 15] { push(&mut a, r) } a.alu_i(5, true, M::R(SP), 8); a.mov(CTX, DI); a.mov(AX, SI); a.mov(BX, DX); for (i, r) in PASS.iter().enumerate() { a.load(*r, M::B(BX, 8 * i as i32)) } a.b.extend([0xFF, 0xD0]); a.alu_i(0, true, M::R(SP), 8); for r in [15, 14, 13, 12, BP, BX] { pop(&mut a, r) } a.b.push(0xC3);
    let ways = ways(&mut a); let mut at = vec![NONE; p.fns.len()]; let mut calls = vec![];
    for (i, f) in p.fns.iter().enumerate() {
        if !keep[i] { continue } if f.params as usize > PASS.len() + MORE { return Err(format!("{}: too many parameters", f.name)) }
        while a.b.len() % 16 != 0 { a.b.push(0xCC) } at[i] = a.b.len() as u32; match crate::pairs::pairs(f) { Some((g, wide)) => Gen::new(&g, wide, &mut a).run(), None => Gen::new(f, vec![false; f.regs as usize], &mut a).run() } calls.append(&mut a.calls);
    }
    for (pos, f) in calls { let d = at[f as usize] as i64 - (pos as i64 + 4); a.b[pos..pos + 4].copy_from_slice(&(d as i32).to_le_bytes()) }
    Ok(Code { bytes: a.b, at, ways })
}
/// The ways between the two stacks. A built-in function always runs on the big stack of the thread; when it has to wait, the
/// task leaves from its own small stack, and calls the function again when it is woken.
fn ways(a: &mut Asm) -> Vec<u32> {
    let kept = [BX, BP, 12, 13, 14]; let mut w = vec![0]; let ctx = |o: i32| M::B(CTX, o); let begin = |a: &mut Asm| { while a.b.len() % 16 != 0 { a.b.push(0xCC) } a.b.len() as u32 };
    // into a task (its memory in DI), from a thread
    w.push(begin(a)); for r in [BX, BP, 12, 13, 14, 15] { push(a, r) } a.alu_i(5, true, M::R(SP), 8); a.mov(CTX, DI); a.store(SP, ctx(C_NATIVE)); a.load(SP, ctx(C_SP)); for r in kept.iter().rev() { pop(a, *r) } a.b.push(0xC3);
    // out of a task, to the thread that runs it
    let out = begin(a) as usize; for r in kept { push(a, r) } a.store(SP, ctx(C_SP)); a.load(SP, ctx(C_NATIVE)); a.alu_i(0, true, M::R(SP), 8); for r in [15, 14, 13, 12, BP, BX] { pop(a, r) } a.b.push(0xC3);
    let leave = |a: &mut Asm| { a.b.push(0xE8); let d = out as i64 - (a.b.len() as i64 + 4); a.i32(d as i32) };
    // the first step: calls what `entry` says, gives the result, and waits for the next call
    let start = begin(a); for (i, r) in PASS.iter().enumerate() { a.load(*r, ctx(C_GO + 8 * i as i32)) } a.op(0, false, &[0xFF], 2, ctx(C_ENTRY), false); a.store(AX, ctx(C_RESULT)); a.q(0xC7, 0, ctx(C_PARKED)); a.i32(crate::wait::DONE as i32); leave(a); a.b.push(0xE9); let d = start as i64 - (a.b.len() as i64 + 4); a.i32(d as i32); w.push(start);
    for h in 0..HELPS {
        w.push(begin(a)); a.alu_i(7, true, ctx(C_NATIVE), 0); a.b.extend([0x75, 0]); let j = a.b.len(); a.op(0, false, &[0xFF], 4, ctx(C_REAL + 8 * h as i32), false); a.b[j - 1] = (a.b.len() - j) as u8;
        let again = h == H_RT; let waits = again || h == H_POKE; push(a, BX); if again { for r in [SI, DX, CX, 8] { push(a, r) } }
        let top = a.b.len(); if again { for (i, r) in [8, CX, DX, SI].iter().enumerate() { a.load(*r, M::B(SP, 8 * i as i32)) } a.mov(DI, CTX) } a.mov(BX, SP); a.load(SP, ctx(C_NATIVE)); a.op(0, false, &[0xFF], 2, ctx(C_REAL + 8 * h as i32), false); a.mov(SP, BX);
        if waits { a.alu_i(7, true, ctx(C_PARKED), 0); a.b.extend([0x74, 0]); let j = a.b.len(); leave(a); if again { a.b.push(0xE9); let d = top as i64 - (a.b.len() as i64 + 4); a.i32(d as i32) } a.b[j - 1] = (a.b.len() - j) as u8 }
        if again { a.alu_i(0, true, M::R(SP), 32) } pop(a, BX); a.b.push(0xC3)
    } w
}
fn push(a: &mut Asm, r: u8) { if r >= 8 { a.b.push(0x41) } a.b.push(0x50 | r & 7) }
fn pop(a: &mut Asm, r: u8) { if r >= 8 { a.b.push(0x41) } a.b.push(0x58 | r & 7) }

type Seg = Vec<(u32, u32)>;
fn meet(a: &Seg, b: &Seg) -> bool { let (mut i, mut j) = (0, 0); if a.len() * 8 < b.len() { return a.iter().any(|x| { let k = b.partition_point(|y| y.1 <= x.0); k < b.len() && b[k].0 < x.1 }) } while i < a.len() && j < b.len() { if a[i].1 <= b[j].0 { i += 1 } else if b[j].1 <= a[i].0 { j += 1 } else { return true } } false }
fn join(a: &Seg, b: &Seg) -> Seg { let mut v: Seg = Vec::with_capacity(a.len() + b.len()); let (mut i, mut j) = (0, 0); while i < a.len() || j < b.len() { let x = if j >= b.len() || i < a.len() && a[i].0 <= b[j].0 { i += 1; a[i - 1] } else { j += 1; b[j - 1] }; match v.last_mut() { Some(l) if l.1 >= x.0 => l.1 = l.1.max(x.1), _ => v.push(x) } } v }

/// Something that stands behind the function.
enum Late { Trap(u32, u32, L, L, i64, Site), Slow { from: u32, back: u32, live: Vec<(L, u32)>, call: usize, a: Vec<(L, L)>, buf: Vec<L>, extra: Vec<(u8, i64)>, to: Option<L>, put: Option<(V, V)> } }
/// A function with more than this on the stack looks for room itself, the others live from the spare part.
const WIDE: i32 = 1 << 10;
struct Gen<'a> { f: &'a IFn, /** registers that hold two numbers */ wide: Vec<bool>, a: &'a mut Asm, loc: Vec<L>, order: Vec<u32>, start: Vec<u32>, depth: Vec<u32>, seg: Vec<Seg>, up: Vec<u32>, home: HashMap<u32, u32>, slots: Vec<Seg>, late: Vec<Late>, saved: Vec<u8>, buf: u32, frame: i32, leaf: bool, fused: Vec<bool>, spot: Vec<bool>, prev: Option<&'a I>, /** this value lives on the stack, but the last instruction left it in X15 too */ just: Option<V>, /** the flags of the processor belong to this value */ flags: Option<V>, blk: Vec<u32>, out: u32, uses: Vec<u32>, keep: HashMap<u32, Vec<(L, u32)>>, to: Vec<u32> }
fn real_call(i: &I) -> bool { matches!(i, I::Call(..) | I::CallV(..) | I::Rt(..) | I::Pack(_) | I::Arith(Op::Rem, NK::F, ..)) }
/// Whether it needs DX for itself.
fn takes_dx(i: &I) -> bool { matches!(i, I::Arith(Op::Div | Op::Rem, NK::I(_), ..) | I::Arith(Op::Mul, NK::I(IK::U64), ..)) }

impl<'a> Gen<'a> {
    fn new(f: &'a IFn, wide: Vec<bool>, a: &'a mut Asm) -> Self { let s = Shape::new(&f.blocks); a.labels.clear(); a.fix.clear(); a.pool.clear(); a.pfix.clear(); a.pool2.clear(); a.pfix2.clear(); a.tables.clear(); Gen { f, wide, a, loc: vec![L::S(0); f.regs as usize], order: line(f, &s), start: vec![], depth: s.depth, seg: vec![], up: (0..f.regs).collect(), home: HashMap::new(), slots: vec![], late: vec![], saved: vec![], buf: 0, frame: 0, leaf: true, fused: vec![], spot: vec![], prev: None, just: None, flags: None, blk: vec![], out: 0, uses: vec![0; f.regs as usize], keep: HashMap::new(), to: vec![0; f.blocks.len()] } }
    fn top(&self, mut v: V) -> V { while self.up[v as usize] != v { v = self.up[v as usize] } v }

    // ---- who gets which register
    fn assign(&mut self) {
        let f = self.f; let n = f.regs as usize; let live = live_in(&f.blocks, f.regs); let mut defs = vec![0u32; n]; let mut one: Vec<Option<i64>> = vec![None; n];
        for i in f.blocks.iter().flatten() { let u = &mut self.uses; i.look(|x| u[x as usize] += 1, |d| defs[d as usize] += 1); if let I::Const(d, k) = i { one[*d as usize] = Some(*k) } } for p in 0..f.params as usize { defs[p] += 1 }
        for v in 0..n { if defs[v] != 1 { one[v] = None } }
        let pair: Vec<Option<i64>> = { let mut p = vec![None; n]; for i in f.blocks.iter().flatten() { if let I::Both(d, x) = i { if defs[*d as usize] == 1 { p[*d as usize] = one[*x as usize] } } } p };
        // a comparison right before its only branch needs no register
        self.fused = vec![false; n]; for c in &f.blocks { if let [.., I::Cmp(_, _, d, ..), I::Br(x, ..)] = &c[..] { if d == x && self.uses[*d as usize] == 1 && defs[*d as usize] == 1 { self.fused[*d as usize] = true } } }
        // positions: an instruction reads at 2k and writes at 2k + 1; the parameters are written at 1
        let mut pos = 1u32; self.start = vec![0; f.blocks.len()]; for b in &self.order { self.start[*b as usize] = pos; pos += f.blocks[*b as usize].len() as u32 }
        let mut seg: Vec<Seg> = vec![vec![]; n]; let (mut wi, mut wf) = (vec![0f64; n], vec![0f64; n]); let mut cross: Vec<(u32, f64)> = vec![]; let mut dx: Seg = vec![]; let mut hint: Vec<Vec<(f64, u32, bool)>> = vec![vec![]; n];
        let mut plain = vec![0f64; n]; let mut mv: Vec<(f64, V, V)> = vec![]; let mut near = vec![]; let mut apart: Vec<(V, V)> = vec![]; self.spot = vec![false; n];
        // a number that is read from memory and used right after it is an operand of that instruction
        for c in &f.blocks { for w in c.windows(2) { if let (I::Get(v, ..) | I::Ld(v, _, _, 0), I::Arith(op, NK::F, _, x, y, _)) = (&w[0], &w[1]) { if *op != Op::Rem && x != y && self.uses[*v as usize] == 1 && defs[*v as usize] == 1 && (y == v || x == v && matches!(op, Op::Add | Op::Mul)) { self.spot[*v as usize] = true } } } }
        for b in self.order.iter().rev() {
            let c = &f.blocks[*b as usize]; let (s, e) = (self.start[*b as usize], self.start[*b as usize] + c.len() as u32); let w = 8f64.powi(self.depth[*b as usize].min(6) as i32); let mut end: HashMap<V, u32> = HashMap::new();
            for t in c.last().unwrap().next() { for (k, x) in live[t as usize].iter().enumerate() { let mut x = *x; while x != 0 { end.insert(k as u32 * 64 + x.trailing_zeros(), 2 * e); x &= x - 1 } } }
            for (k, i) in c.iter().enumerate().rev() {
                let q = s + k as u32; if real_call(i) { cross.push((q, w)) } if takes_dx(i) { dx.push((2 * q, 2 * q + 2)) }
                if let Some(d) = i.def() { let e = end.remove(&d).unwrap_or(2 * q + 2); seg[d as usize].push((2 * q + 1, e)); }
                if let I::Own(_, _, p, x, _) = i { for u in [p, x] { end.entry(*u).or_insert(2 * q + 2); } } i.uses(|u| { end.entry(u).or_insert(2 * q + 1); });
                let mut fl = |v: V| wf[v as usize] += w; let mut other = |v: V| wi[v as usize] += w;
                match i { I::Arith(op, _, d, x, y, _) => { near.push((0.5 * w, *d, *x)); if matches!(op, Op::Add | Op::Mul) { near.push((0.4 * w, *d, *y)) } else { apart.push((*d, *y)) } } I::Bits(o, _, d, x, y) => { near.push((0.5 * w, *d, *x)); if !matches!(o, BO::Sub | BO::Shl | BO::Shr) { near.push((0.4 * w, *d, *y)) } } I::Uniq(d, x, _) | I::Own(d, x, ..) => near.push((w, *d, *x)), I::Arith2(op, d, x, y) => { near.push((0.5 * w, *d, *x)); if matches!(op, Op::Add | Op::Mul) { near.push((0.4 * w, *d, *y)) } else { apart.push((*d, *y)) } } I::Join(d, x, y) | I::Sums(d, x, y) => { near.push((0.5 * w, *d, *x)); apart.push((*d, *y)) } I::Sqrt2(d, x) | I::Half(d, x, false) | I::Sum2(d, x) | I::Both(d, x) => near.push((0.3 * w, *d, *x)), _ => {} }
                match i { I::Get2(d, x, _) => { fl(*d); other(*x) } I::Put2(x, _, v) => { other(*x); fl(*v) } I::Both(d, x) | I::Sum2(d, x) | I::Half(d, x, _) | I::Sqrt2(d, x) | I::Upper2(d, x) => { fl(*d); fl(*x) } I::Join(d, x, y) | I::Sums(d, x, y) => { fl(*d); fl(*x); fl(*y) } I::Load2(d, x, _, y, _) => { fl(*d); other(*x); other(*y) } I::Arith2(_, d, x, y) => { fl(*d); fl(*x); fl(*y) } I::Arith(_, NK::F, d, x, y, _) => { fl(*d); fl(*x); fl(*y) } I::Cmp(_, NK::F, d, x, y) => { fl(*x); fl(*y); other(*d) } I::Neg(NK::F, d, x, _) | I::Float(_, d, x) => { fl(*d); fl(*x) } I::Conv(a, t, d, x, _) => { if *a == NK::F { fl(*x) } else { other(*x) } if *t == NK::F { fl(*d) } else { other(*d) } }
                    I::Mov(d, x) => { plain[*d as usize] += w; plain[*x as usize] += w; mv.push((w, *d, *x)) } I::Get(d, x, _) => { plain[*d as usize] += w; other(*x) } I::Ld(d, p, x, _) => { plain[*d as usize] += w; other(*p); other(*x) } I::St(p, x, v, _) => { other(*p); other(*x); plain[*v as usize] += w } I::Put(x, _, v) => { other(*x); plain[*v as usize] += w } I::Push(x, v, _) => { other(*x); plain[*v as usize] += w }
                    I::Call(_, _, a) => for (k, x) in a.iter().enumerate() { plain[*x as usize] += w; if let Some(r) = PASS.get(k) { hint[*x as usize].push((w, *r as u32, true)) } }, I::Rt(_, _, a, _) | I::New(_, _, _, a) => a.iter().for_each(|x| plain[*x as usize] += w), i => i.look(&mut other, |_| {}) } if let I::Call(d, ..) | I::Rt(d, ..) | I::CallV(d, ..) | I::New(d, ..) = i { plain[*d as usize] += w }
            }
            for (v, e) in end { seg[v as usize].push((2 * s, e)) }
        }
        for p in 0..f.params as usize { plain[p] += 1.; if let Some(r) = PASS.get(p) { hint[p].push((1., *r as u32, true)) } // from the start of the function to the first use
            let first = 2 * self.start[self.order[0] as usize]; if let Some(l) = seg[p].last_mut() { if l.0 == first { l.0 = 1 } else { seg[p].push((1, 2)) } } else { seg[p].push((1, 2)) } }
        for s in &mut seg { s.sort_unstable(); let mut o: Seg = Vec::with_capacity(s.len()); for x in s.drain(..) { match o.last_mut() { Some(l) if l.1 >= x.0 => l.1 = l.1.max(x.1), _ => o.push(x) } } *s = o }
        // registers that are only copies of each other become one, where they are never needed at the same time
        mv.sort_by(|a, b| b.0.total_cmp(&a.0)); let skip = |v: V| one[v as usize].is_some();
        for (_, d, s) in &mv { if skip(*s) || skip(*d) { continue } let (a, b) = (self.top(*d), self.top(*s)); if a == b { continue } let (ka, kb) = (wf[a as usize] - wi[a as usize], wf[b as usize] - wi[b as usize]); if ka * kb < 0. || meet(&seg[a as usize], &seg[b as usize]) { continue }
            self.up[a as usize] = b; let (a, b) = (a as usize, b as usize); let j = join(&seg[a], &seg[b]); seg[b] = j; seg[a] = vec![]; wf[b] += wf[a]; wi[b] += wi[a]; plain[b] += plain[a]; let h = std::mem::take(&mut hint[a]); hint[b].extend(h) }
        for (w, d, s) in &mv { if skip(*s) || skip(*d) { continue } let (a, b) = (self.top(*d), self.top(*s)); if a != b { hint[a as usize].push((*w, b, false)); hint[b as usize].push((*w, a, false)) } }
        for (w, d, s) in near { if skip(s) || skip(d) { continue } let (a, b) = (self.top(d), self.top(s)); if a != b && !meet(&seg[a as usize], &seg[b as usize]) { hint[a as usize].push((w, b, false)); hint[b as usize].push((w, a, false)) } }
        // `d = x - y` needs one more move when `d` is where `y` was
        let mut not: HashMap<V, Vec<V>> = HashMap::new(); for (d, y) in apart { let (a, b) = (self.top(d), self.top(y)); if a != b { not.entry(a).or_default().push(b); not.entry(b).or_default().push(a) } }
        cross.sort_unstable_by_key(|x| x.0); dx.sort_unstable();
        let mut busy: Vec<Seg> = vec![vec![]; 32]; busy[DX as usize] = dx; let mut todo: Vec<(f64, V, f64, f64)> = vec![];
        for v in 0..f.regs { let i = v as usize; if self.up[i] != v { continue } if let Some(k) = one[i] { self.loc[i] = L::K(k); continue } if let Some(k) = pair[i] { self.loc[i] = L::KK(k); continue } if self.fused[i] || self.spot[i] || seg[i].is_empty() { self.loc[i] = L::R(AX); continue }
            let c: f64 = seg[i].iter().map(|s| { let k = cross.partition_point(|c| 2 * c.0 < s.0); cross[k..].iter().take_while(|c| 2 * c.0 + 1 < s.1).map(|c| c.1).sum::<f64>() }).sum(); let w = wi[i] + wf[i] + plain[i]; let len: u32 = seg[i].iter().map(|s| s.1 - s.0).sum(); todo.push((w / (len as f64 + 4.), v, w, c)) }
        todo.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        for (_, v, w, c) in todo {
            let i = v as usize; let float = wf[i] > wi[i]; let base = if float { 16 } else { 0 }; let mut h = std::mem::take(&mut hint[i]); h.sort_by(|a, b| b.0.total_cmp(&a.0));
            let mut try_: Vec<u8> = h.iter().filter_map(|(_, r, fixed)| if *fixed { if float { None } else { Some(*r as u8) } } else { match self.loc[*r as usize] { L::R(r) if !float && r != AX => Some(r), L::X(r) if float => Some(r), _ => None } }).collect();
            let keep = |try_: &mut Vec<u8>| if !float { let mut k = KEEP.to_vec(); k.sort_by_key(|r| !self.saved.contains(r)); try_.extend(k) }; let lose = |try_: &mut Vec<u8>| if float { try_.extend(0..14u8) } else { try_.extend(LOSE) };
            if c == 0. { lose(&mut try_); keep(&mut try_) } else { try_.retain(|r| !float && KEEP.contains(r)); keep(&mut try_); if w > 2. * c { lose(&mut try_) } }
            if let Some(n) = not.get(&v) { let bad: Vec<u8> = n.iter().filter_map(|o| match self.loc[*o as usize] { L::X(r) if float => Some(r), L::R(r) if !float => Some(r), _ => None }).collect(); try_.sort_by_key(|r| bad.contains(r)) }
            let got = try_.into_iter().find(|r| (float || !KEEP.contains(r) || w > 2. || self.saved.contains(r)) && !meet(&busy[base + *r as usize], &seg[i]));
            self.loc[i] = match got { Some(r) => { busy[base + r as usize] = join(&busy[base + r as usize], &seg[i]); if !float && KEEP.contains(&r) && !self.saved.contains(&r) { self.saved.push(r) } if float { L::X(r) } else { L::R(r) } } None => { let s = self.slot(&seg[i], self.wide[i]); self.home.insert(v, s); L::S(s) } };
        }
        for v in 0..f.regs { let t = self.top(v); self.loc[v as usize] = self.loc[t as usize] } self.seg = seg;
        // values that live in a register that calls change have a place on the stack for that time
        for v in 0..f.regs { let i = v as usize; if self.up[i] == v && !self.home.contains_key(&v) && !self.fused[i] && !self.spot[i] && !self.seg[i].is_empty() && match self.loc[i] { L::R(r) => LOSE.contains(&r), L::X(_) => true, _ => false } && self.wide.len() > i { let s = self.slot(&self.seg[i].clone(), self.wide[i]); self.home.insert(v, s); } }
    }
    fn slot(&mut self, s: &Seg, two: bool) -> u32 {
        if two { for i in 1..self.slots.len().min(200) { if !meet(&self.slots[i - 1], s) && !meet(&self.slots[i], s) { for b in &mut self.slots[i - 1..=i] { *b = join(b, s) } return i as u32 - 1 } } self.slots.extend([s.clone(), s.clone()]); return self.slots.len() as u32 - 2 }
        for (i, b) in self.slots.iter_mut().enumerate().take(200) { if !meet(b, s) { *b = join(b, s); return i as u32 } } self.slots.push(s.clone()); self.slots.len() as u32 - 1 }
    /// For every instruction that calls something: the registers that the call would destroy although they are needed later.
    fn spare(&mut self) {
        let mut at: Vec<u32> = vec![]; for b in &self.order { for (k, i) in self.f.blocks[*b as usize].iter().enumerate() { if real_call(i) || matches!(i, I::Drop(..) | I::Uniq(..) | I::Own(..) | I::New(..) | I::Push(..) | I::Poll) { at.push(self.start[*b as usize] + k as u32) } } } at.sort_unstable();
        let mut hs: Vec<_> = self.home.iter().map(|x| (*x.0, *x.1)).collect(); hs.sort_unstable();
        for (v, s) in hs { let l = match self.loc[v as usize] { L::S(_) => continue, L::X(r) if self.wide[v as usize] => L::Y(r), l => l }; for (a, e) in &self.seg[v as usize] { let i = at.partition_point(|k| 2 * k < *a); for k in at[i..].iter().take_while(|k| 2 * **k + 1 < *e) { self.keep.entry(*k).or_default().push((l, s)) } } }
    }

    // ---- places
    fn s(&self, s: u32) -> M { M::B(SP, (8 * (self.buf + s)) as i32) }
    fn at(&self, v: V) -> L { if self.just == Some(v) { return L::X(X15) } self.loc[v as usize] }
    fn stop(&mut self, why: u32, c: u8, x: L, y: L, k: i64, s: Site) { let l = self.a.label(); self.a.jc(c, l); self.late.push(Late::Trap(l, why, x, y, k, s)) }
    /// The value in a machine register: its own, or `t`.
    fn g(&mut self, v: V, t: u8) -> u8 { match self.at(v) { L::R(r) => r, l => { self.put(L::R(t), l); t } } }
    fn x(&mut self, v: V, t: u8) -> u8 { match self.at(v) { L::X(r) => r, l => { self.put(L::X(t), l); t } } }
    /// Where a result is calculated; `fin` brings it home.
    fn d(&self, v: V) -> u8 { if let L::R(r) = self.at(v) { r } else { AX } }
    fn dx(&self, v: V) -> u8 { if let L::X(r) = self.at(v) { r } else { X15 } }
    fn fin(&mut self, v: V, r: u8) { let l = self.loc[v as usize]; self.put(l, L::R(r)) }
    fn finx(&mut self, v: V, r: u8) { let l = self.loc[v as usize]; self.put(l, L::X(r)) }
    /// The second operand of an instruction, from memory when it lives there. A number that is too long goes to `t`.
    fn m(&mut self, v: V, t: u8) -> M { match self.at(v) { L::R(r) => M::R(r), L::S(s) => self.s(s), l => { self.put(L::R(t), l); M::R(t) } } }
    fn mx(&mut self, v: V, t: u8) -> M { match self.at(v) { L::X(r) => M::R(r), L::S(s) => self.s(s), L::K(k) => self.a.lit(k), l => { self.put(L::X(t), l); M::R(t) } } }
    /// Both numbers of a pair in a register, and a pair that was calculated in `r` to its place.
    fn y(&mut self, v: V, t: u8) -> u8 { match self.at(v) { L::X(r) => r, L::S(s) => { self.put(L::Y(t), L::S(s)); t } L::KK(k) => { let m = self.a.lit2(k); self.a.sse(0, 0x28, t, m); t } _ => unreachable!("a pair lives with decimal numbers") } }
    fn pair(&mut self, v: V, r: u8) { if let L::S(s) = self.at(v) { self.put(L::S(s), L::Y(r)) } }
    fn small(&self, v: V) -> Option<i32> { if let L::K(k) = self.at(v) { i32::try_from(k).ok() } else { None } }
    /// Moves one value; memory to memory goes through CX. The flags stay.
    fn put(&mut self, d: L, s: L) {
        if d == s { return }
        match (d, s) {
            (L::R(d), L::R(s)) => self.a.mov(d, s), (L::R(d), L::S(s)) => { let m = self.s(s); self.a.load(d, m) } (L::R(d), L::K(k)) => self.a.imm_quiet(d, k), (L::R(d), L::X(s)) => self.a.from_x(d, s),
            (L::X(d), L::X(s)) => self.a.fmov(d, s), (L::X(d), L::R(s)) => self.a.to_x(d, s), (L::X(d), L::S(s)) => { let m = self.s(s); self.a.sse(0xF2, 0x10, d, m) } (L::X(d), L::K(0)) => self.a.sse(0, 0x57, d, M::R(d)), (L::X(d), L::K(k)) => { let m = self.a.lit(k); self.a.sse(0xF2, 0x10, d, m) }
            (L::S(d), L::R(s)) => { let m = self.s(d); self.a.store(s, m) } (L::S(d), L::X(s)) => { let m = self.s(d); self.a.sse(0xF2, 0x11, s, m) }
            (L::S(d), L::K(k)) if k as i32 as i64 == k => { let m = self.s(d); self.a.q(0xC7, 0, m); self.a.i32(k as i32) }
            (L::S(_), L::S(_) | L::K(_)) => { self.put(L::R(CX), s); self.put(d, L::R(CX)) } (L::Y(d), L::S(s)) => { let m = self.s(s); self.a.sse(0x66, 0x10, d, m) } (L::S(d), L::Y(s)) => { let m = self.s(d); self.a.sse(0x66, 0x11, s, m) } (L::K(_) | L::KK(_), _) | (L::Y(_), _) | (_, L::Y(_) | L::KK(_)) => unreachable!("a number is never written, a pair goes to its own place"),
        }
    }
    /// Many moves at the same moment. AX and CX must be free.
    fn puts(&mut self, mut mv: Vec<(L, L)>) { mv.retain(|m| m.0 != m.1); while !mv.is_empty() { if let Some(i) = mv.iter().position(|m| !mv.iter().any(|x| x.1 == m.0 && x.0 != m.0)) { let (d, s) = mv.swap_remove(i); self.put(d, s) } else { let s = mv[0].1; self.put(L::R(AX), s); for m in &mut mv { if m.1 == s { m.1 = L::R(AX) } } } } }
    fn save(&mut self, l: &[(L, u32)]) { for (r, s) in l { self.put(L::S(*s), *r) } }
    fn back(&mut self, l: &[(L, u32)]) { for (r, s) in l { self.put(*r, L::S(*s)) } }

    // ---- one function
    fn run(mut self) {
        self.assign(); self.spare(); let f = self.f;
        self.leaf = !f.blocks.iter().flatten().any(|i| matches!(i, I::Call(..) | I::CallV(..)));
        self.buf = f.blocks.iter().flatten().map(|i| match i { I::Rt(_, _, a, _) | I::New(_, _, _, a) => a.len() as u32, I::Pack(p) => p.args.len() as u32 + 2, _ => 0 }).max().unwrap_or(0);
        // calls want the stack at a multiple of 16; the return address is there already
        let mut words = self.buf + self.slots.len() as u32; if (words + self.saved.len() as u32) % 2 == 0 { words += 1 } self.frame = 8 * words as i32;
        self.blk = f.blocks.iter().map(|_| self.a.label()).collect(); self.out = self.a.label(); let deep = self.a.label();
        let look = !self.leaf || self.frame > WIDE; let retry = self.a.label(); self.a.here(retry); if look { if self.frame > WIDE { self.a.q(0x8D, AX, M::B(SP, -self.frame)); self.a.alu(7, true, AX, M::B(CTX, C_LIMIT)) } else { self.a.alu(7, true, SP, M::B(CTX, C_LIMIT)) } self.a.jc(B, deep) }
        for r in self.saved.clone() { push(self.a, r) } self.a.alu_i(5, true, M::R(SP), self.frame); let mut k = 4096; while k < self.frame { self.a.alu_i(1, true, M::B(SP, self.frame - k), 0); k += 4096 }
        let mut mv = vec![]; for p in 0..f.params { let l = self.at(p); if self.uses[p as usize] == 0 || matches!(l, L::K(_)) { continue } match PASS.get(p as usize) { Some(r) => mv.push((l, L::R(*r))), None => {} } } self.puts(mv);
        for p in PASS.len() as u32..f.params { if self.uses[p as usize] == 0 { continue } let l = self.at(p); let m = M::B(CTX, C_MORE + 8 * (p as i32 - PASS.len() as i32)); match l { L::R(r) => self.a.load(r, m), l => { self.a.load(AX, m); self.put(l, L::R(AX)) } } }
        // blocks that have nothing left to do are passed over
        let empty: Vec<Option<u32>> = f.blocks.iter().map(|c| { let (l, c) = c.split_last()?; if let I::Jmp(t) = l { c.iter().all(|i| match i { I::Const(d, _) => matches!(self.at(*d), L::K(_)), I::Mov(d, s) => self.at(*d) == self.at(*s), _ => false }).then_some(*t) } else { None } }).collect();
        for b in 0..self.to.len() { let mut t = b; for _ in 0..self.to.len() { match empty[t] { Some(n) if n as usize != t => t = n as usize, _ => break } } self.to[b] = t as u32 }
        let first = self.to[0]; let order: Vec<u32> = self.order.iter().copied().filter(|b| self.to[*b as usize] == *b).collect(); if order.first() != Some(&first) { let l = self.blk[first as usize]; self.a.jmp(l) }
        for (n, b) in order.iter().enumerate() {
            let c = &f.blocks[*b as usize]; self.a.here(self.blk[*b as usize]); let s = self.start[*b as usize]; let after = order.get(n + 1).copied().unwrap_or(NONE);
            for (k, i) in c.iter().enumerate() { let next = c.get(k + 1); self.prev = if k > 0 { c.get(k - 1) } else { None }; self.one(i, next, s + k as u32, after) }
        }
        // ---- what rarely happens
        let trap = self.a.label(); let mut traps = false;
        for l in std::mem::take(&mut self.late) { match l {
            Late::Trap(l, why, x, y, k, s) => { traps = true; self.a.here(l); if why == T_RANGE || why == T_CONV { self.puts(vec![(L::R(DX), x), (L::R(CX), y)].into_iter().filter(|m| m.0 != m.1).collect()) } self.a.imm(SI, why as i64); self.a.imm(8, k); if s != 0 { self.a.imm(9, s as i64) } self.a.jmp(trap) }
            Late::Slow { from, back, live, call, a, buf, extra, to, put } => {
                self.a.here(from); self.save(&live); for (i, x) in buf.iter().enumerate() { let m = M::B(SP, 8 * i as i32); match x { L::R(r) => self.a.store(*r, m), x => { self.put(L::R(AX), *x); self.a.store(AX, m) } } }
                self.puts(a); for (r, k) in extra { self.a.imm(r, k) } if call == H_NEW { self.a.mov(CX, SP) } self.a.mov(DI, CTX); self.a.help(call); if call == H_POKE { self.a.alu_i(7, true, M::B(CTX, C_TRAP), 0); let o = self.out; self.a.jc(NE, o) } self.back(&live); if let Some(t) = to { self.put(t, L::R(AX)) } if let Some((p, i)) = put { let L::R(t) = to.unwrap() else { self.put(L::X(X15), to.unwrap()); let m = self.place(p, i, ek::W8); self.a.sse(0xF2, 0x11, X15, m); self.a.jmp(back); continue }; let m = self.place(p, i, ek::W8); self.a.store(t, m) } self.a.jmp(back)
            }
        } }
        if traps { self.a.here(trap); self.a.mov(DI, CTX); self.a.help(H_TRAP) }
        let out = self.out; self.a.here(out); self.a.alu_i(0, true, M::R(SP), self.frame); self.a.b.push(0xF9); for r in self.saved.clone().into_iter().rev() { pop(self.a, r) } self.a.b.push(0xC3);
        if look { // no room, or somebody poked: the parameters wait meanwhile
            self.a.here(deep); for r in PASS { push(self.a, r) } self.a.imm(SI, 1); self.a.mov(DI, CTX); self.a.help(H_POKE); for r in PASS.iter().rev() { pop(self.a, *r) } self.a.alu_i(7, true, M::B(CTX, C_TRAP), 0); self.a.jc(E, retry); self.a.b.extend([0xF9, 0xC3]) }
        // ---- numbers and jumps
        for (pos, l) in &self.a.fix { let d = self.a.labels[*l as usize] as i64 - (*pos as i64 + 4); debug_assert!(self.a.labels[*l as usize] != usize::MAX); self.a.b[*pos..*pos + 4].copy_from_slice(&(d as i32).to_le_bytes()) }
        for (pos, base, l) in std::mem::take(&mut self.a.tables) { let d = self.a.labels[l as usize] as i64 - base as i64; self.a.b[pos..pos + 4].copy_from_slice(&(d as i32).to_le_bytes()) }
        if !self.a.pool2.is_empty() { while self.a.b.len() % 16 != 0 { self.a.b.push(0xCC) } let base = self.a.b.len(); for v in std::mem::take(&mut self.a.pool2) { for _ in 0..2 { self.a.b.extend(v.to_le_bytes()) } } for (pos, k) in std::mem::take(&mut self.a.pfix2) { let d = (base + 16 * k as usize) as i64 - (pos as i64 + 4); self.a.b[pos..pos + 4].copy_from_slice(&(d as i32).to_le_bytes()) } }
        if !self.a.pool.is_empty() { while self.a.b.len() % 8 != 0 { self.a.b.push(0xCC) } let base = self.a.b.len(); for v in std::mem::take(&mut self.a.pool) { self.a.b.extend(v.to_le_bytes()) } for (pos, k) in std::mem::take(&mut self.a.pfix) { let d = (base + 8 * k as usize) as i64 - (pos as i64 + 4); self.a.b[pos..pos + 4].copy_from_slice(&(d as i32).to_le_bytes()) } }
    }
    fn go(&mut self, c: C, y: u32, n: u32, after: u32) {
        let (y, n) = (self.to[y as usize], self.to[n as usize]);
        let (ly, ln) = (self.blk[y as usize], self.blk[n as usize]);
        match c {
            C::One(c) => if after == y { self.a.jc(c ^ 1, ln) } else { self.a.jc(c, ly); if after != n { self.a.jmp(ln) } },
            C::EqF => { self.a.jc(P, ln); if after == y { self.a.jc(NE, ln) } else { self.a.jc(E, ly); if after != n { self.a.jmp(ln) } } }
            C::NeF => { self.a.jc(P, ly); if after == y { self.a.jc(E, ln) } else { self.a.jc(NE, ly); if after != n { self.a.jmp(ln) } } }
        }
    }
    /// Compares and says which condition means yes.
    fn cmp(&mut self, mut op: Op, k: NK, mut x: V, mut y: V) -> C {
        let turn = |o: Op| match o { Op::Lt => Op::Gt, Op::Gt => Op::Lt, Op::Le => Op::Ge, Op::Ge => Op::Le, o => o };
        if k == NK::F { if matches!(op, Op::Lt | Op::Le) { std::mem::swap(&mut x, &mut y); op = turn(op) } let a = self.x(x, X15); let m = self.mx(y, X14); self.a.sse(0x66, 0x2E, a, m); return match op { Op::Eq => C::EqF, Op::Ne => C::NeF, Op::Gt => C::One(A), _ => C::One(AE) } }
        if matches!(self.at(x), L::K(_)) { std::mem::swap(&mut x, &mut y); op = turn(op) }
        match (self.at(x), self.small(y)) { (L::R(r), Some(0)) => self.a.test(r), (L::K(_), _) | (L::X(_), _) => { let r = self.g(x, AX); let m = self.m(y, CX); self.a.alu(7, true, r, m) } (_, Some(v)) => { let m = self.m(x, AX); self.a.alu_i(7, true, m, v) } _ => { let r = self.g(x, AX); let m = self.m(y, CX); self.a.alu(7, true, r, m) } }
        let u = k == NK::I(IK::U64); C::One(match op { Op::Eq => E, Op::Ne => NE, Op::Lt => if u { B } else { LT }, Op::Le => if u { BE } else { LE }, Op::Gt => if u { A } else { GT }, _ => if u { AE } else { GE } })
    }
    fn set(&mut self, d: V, c: C) { let (cc, more) = match c { C::One(c) => (c, None), C::EqF => (E, Some((NP, 0x20u8))), C::NeF => (NE, Some((P, 0x08))) }; self.a.op(0, false, &[0x0F, 0x90 | cc], 0, M::R(AX), true); if let Some((c2, o)) = more { self.a.op(0, false, &[0x0F, 0x90 | c2], 0, M::R(CX), true); self.a.op(0, false, &[o], CX, M::R(AX), true) } let r = self.d(d); self.a.op(0, false, &[0x0F, 0xB6], r, M::R(AX), true); self.fin(d, r) }
    /// Stops when `r` is not a number of kind `k`. It was calculated with 64 bits.
    fn fit(&mut self, r: u8, k: IK, why: u32, x: L, code: i64, s: Site) {
        match k { IK::U8 | IK::U16 => { self.a.alu_i(7, true, M::R(r), if k == IK::U8 { 255 } else { 65535 }); self.stop(why, A, x, L::K(0), code, s) } IK::U32 => { self.a.op(0, false, &[0x8B], CX, M::R(r), false); self.a.alu(7, true, CX, M::R(r)); self.stop(why, NE, x, L::K(0), code, s) }
            IK::I8 | IK::I16 | IK::I32 => { self.wide(CX, r, k); self.a.alu(7, true, CX, M::R(r)); self.stop(why, NE, x, L::K(0), code, s) } _ => {} }
    }
    /// Keeps the low bits of `s` as a number of kind `k`.
    fn wide(&mut self, d: u8, s: u8, k: IK) { let m = M::R(s); match k { IK::U8 => self.a.op(0, false, &[0x0F, 0xB6], d, m, true), IK::I8 => self.a.op(0, true, &[0x0F, 0xBE], d, m, true), IK::U16 => self.a.op(0, false, &[0x0F, 0xB7], d, m, false), IK::I16 => self.a.op(0, true, &[0x0F, 0xBF], d, m, false), IK::U32 => self.a.op(0, false, &[0x8B], d, m, false), IK::I32 => self.a.op(0, true, &[0x63], d, m, false), _ => self.a.mov(d, s) } }
    /// `d = x op y` for an operation of two operands; `y` may be where `d` is.
    fn two(&mut self, d: V, x: V, y: V, swap: bool, mut f: impl FnMut(&mut Self, u8, Result<i32, M>)) -> u8 {
        let r = self.d(d); let (mut x, mut y) = (x, y); if swap && self.at(y) == L::R(r) && self.at(x) != L::R(r) { std::mem::swap(&mut x, &mut y) }
        if let Some(v) = self.small(y) { let l = self.at(x); self.put(L::R(r), l); f(self, r, Ok(v)); return r }
        let m = if self.at(y) == L::R(r) && self.at(x) != L::R(r) { self.a.mov(CX, r); M::R(CX) } else { self.m(y, CX) }; let l = self.at(x); if let (L::S(_), true) = (l, matches!(m, M::R(CX))) { let L::S(s) = l else { unreachable!() }; let q = self.s(s); self.a.load(r, q) } else { self.put(L::R(r), l) } f(self, r, Err(m)); r
    }
    fn shift(&mut self, k: u8, w: bool, r: u8, by: u8) { if by > 0 { self.a.op(0, w, &[0xC1], k, M::R(r), false); self.a.b.push(by) } }
    fn arith(&mut self, op: Op, k: IK, d: V, x: V, y: V, s: Site) {
        let code = kn(NK::I(k)); let big = matches!(k, IK::I64 | IK::U64);
        if matches!(op, Op::Div | Op::Rem) { return self.divide(op == Op::Div, k, d, x, y, s) }
        if op == Op::Mul && k == IK::U64 { let l = self.at(x); self.put(L::R(AX), l); let m = self.m(y, CX); self.a.q(0xF7, 4, m); self.stop(T_OVER, O, L::K(0), L::K(0), code, s); return self.fin(d, AX) }
        let r = match op { Op::Add => self.two(d, x, y, true, |g, r, m| match m { Ok(v) => g.a.alu_i(0, true, M::R(r), v), Err(m) => g.a.alu(0, true, r, m) }), Op::Sub => self.two(d, x, y, false, |g, r, m| match m { Ok(v) => g.a.alu_i(5, true, M::R(r), v), Err(m) => g.a.alu(5, true, r, m) }), _ => self.two(d, x, y, true, |g, r, m| g.times(r, m)) };
        if big { self.stop(T_OVER, if k == IK::I64 { O } else { B }, L::K(0), L::K(0), code, s) } else { self.fit(r, k, T_OVER, L::K(0), code, s) } self.fin(d, r)
    }
    fn times(&mut self, r: u8, m: Result<i32, M>) { match m { Ok(v) => { self.a.q(0x69, r, M::R(r)); self.a.i32(v) } Err(m) => self.a.op(0, true, &[0x0F, 0xAF], r, m, false) } }
    fn divide(&mut self, div: bool, k: IK, d: V, x: V, y: V, s: Site) {
        let code = kn(NK::I(k)); let r = self.d(d); let plus = matches!(k, IK::U8 | IK::U16 | IK::U32); let res = |g: &mut Self, a: u8| g.fin(d, a);
        if let L::K(c) = self.at(y) { if c > 1 && (k != IK::U64 || c & (c - 1) == 0) {
            // dividing by a known number: shifts, or a multiplication with its inverse
            let lx = self.at(x); let bits = c.trailing_zeros() as u8;
            if c & (c - 1) == 0 {
                self.put(L::R(AX), lx);
                if plus || k == IK::U64 { if div { self.shift(5, true, AX, bits) } else if c - 1 <= i32::MAX as i64 { self.a.alu_i(4, true, M::R(AX), (c - 1) as i32) } else { self.a.imm(CX, c - 1); self.a.alu(4, true, AX, M::R(CX)) } return res(self, AX) }
                self.a.mov(CX, AX); self.shift(7, true, CX, 63); self.shift(5, true, CX, 64 - bits); self.a.alu(0, true, AX, M::R(CX)); // toward zero
                if div { self.shift(7, true, AX, bits) } else { if c - 1 <= i32::MAX as i64 { self.a.alu_i(4, true, M::R(AX), (c - 1) as i32) } else { self.a.imm(DX, c - 1); self.a.alu(4, true, AX, M::R(DX)) } self.a.alu(5, true, AX, M::R(CX)) }
                return res(self, AX)
            }
            let (mg, sh) = magic(c); let m = match lx { L::R(q) => M::R(q), L::S(q) => self.s(q), l => { self.put(L::R(CX), l); M::R(CX) } }; self.a.imm(AX, mg); self.a.q(0xF7, 5, m); if mg < 0 { self.a.alu(0, true, DX, m) } self.shift(7, true, DX, sh);
            if !plus { self.a.load(AX, m); self.shift(5, true, AX, 63); self.a.alu(0, true, DX, M::R(AX)) } if div { return res(self, DX) }
            if c <= i32::MAX as i64 { self.a.q(0x69, DX, M::R(DX)); self.a.i32(c as i32) } else { self.a.imm(AX, c); self.a.op(0, true, &[0x0F, 0xAF], DX, M::R(AX), false) } self.a.load(AX, m); self.a.alu(5, true, AX, M::R(DX)); return res(self, AX)
        } }
        let q = self.g(y, CX); self.a.test(q); self.stop(T_ZERO, E, L::K(0), L::K(0), code, s); let lx = self.at(x); let (fast, end) = (self.a.label(), self.a.label());
        if k != IK::U64 && !plus {
            // by minus one the machine instruction would stop the whole program at the smallest number
            let ok = self.a.label(); self.a.alu_i(7, true, M::R(q), -1); self.a.jc(NE, ok); if div { self.put(L::R(AX), lx); self.a.q(0xF7, 3, M::R(AX)); if k == IK::I64 { self.stop(T_OVER, O, L::K(0), L::K(0), code, s) } else { let dq = DX; self.wide(dq, AX, k); self.a.alu(7, true, dq, M::R(AX)); self.stop(T_OVER, NE, L::K(0), L::K(0), code, s) } } else { self.a.imm(AX, 0) } self.a.jmp(end); self.a.here(ok)
        }
        self.put(L::R(AX), lx); if !matches!(k, IK::I64 | IK::U64) && !plus { self.a.b.extend([0x48, 0x99]); self.a.q(0xF7, 7, M::R(q)) } else {
            // many processors divide short numbers much faster
            if !plus { self.a.mov(DX, AX); self.a.alu(1, true, DX, M::R(q)); self.shift(5, true, DX, 32); self.a.jc(E, fast); if k == IK::U64 { self.a.imm(DX, 0); self.a.q(0xF7, 6, M::R(q)) } else { self.a.b.extend([0x48, 0x99]); self.a.q(0xF7, 7, M::R(q)) } if !div { self.a.mov(AX, DX) } self.a.jmp(end); self.a.here(fast) }
            self.a.imm(DX, 0); self.a.op(0, false, &[0xF7], 6, M::R(q), false)
        }
        if !div { self.a.mov(AX, DX) } self.a.here(end); let _ = r; res(self, AX)
    }
    /// The address of element `i` behind `p`, whose elements have kind `e`.
    fn place(&mut self, p: V, i: V, e: u8) -> M { let w = width(e).trailing_zeros() as u8; let b = self.g(p, AX); if let L::K(k) = self.at(i) { if let Ok(o) = i32::try_from(k << w) { if k >= 0 { return M::B(b, o) } } } let x = self.g(i, CX); M::I(b, x, w, 0) }
    /// Writes a value as kind `e`; the address may use both short-time registers.
    fn write(&mut self, v: V, m: M, e: u8) {
        let w = width(e); let l = self.at(v); let one = |g: &mut Self, r: u8, m: M| match w { 1 => g.a.op(0, false, &[0x88], r, m, true), 2 => g.a.op(0x66, false, &[0x89], r, m, false), 4 => g.a.op(0, false, &[0x89], r, m, false), _ => g.a.store(r, m) };
        match l {
            L::R(r) => one(self, r, m), L::X(r) if w == 8 => self.a.sse(0xF2, 0x11, r, m),
            L::K(k) if w < 8 || k as i32 as i64 == k => match w { 1 => { self.a.op(0, false, &[0xC6], 0, m, false); self.a.b.push(k as u8) } 2 => { self.a.op(0x66, false, &[0xC7], 0, m, false); self.a.b.extend((k as i16).to_le_bytes()) } _ => { self.a.op(0, w == 8, &[0xC7], 0, m, false); self.a.i32(k as i32) } },
            l => if w == 8 { self.put(L::X(X15), l); self.a.sse(0xF2, 0x11, X15, m) } else { self.a.q(0x8D, AX, m); self.put(L::R(CX), l); one(self, CX, M::B(AX, 0)) },
        }
    }
    fn slow(&mut self, k: u32, call: usize, a: Vec<(L, L)>) -> (u32, u32) { let (from, back) = (self.a.label(), self.a.label()); let live = self.keep.get(&k).cloned().unwrap_or_default(); self.late.push(Late::Slow { from, back, live, call, a, buf: vec![], extra: vec![], to: None, put: None }); (from, back) }
    fn pass(&mut self, a: &[V]) -> Vec<(L, L)> { for (i, v) in a.iter().enumerate().skip(PASS.len()) { let r = self.g(*v, AX); self.a.store(r, M::B(CTX, C_MORE + 8 * (i - PASS.len()) as i32)) } a.iter().zip(PASS).map(|(v, r)| (L::R(r), self.at(*v))).collect() }

    // ---- one instruction
    fn one(&mut self, i: &I, next: Option<&I>, k: u32, after: u32) {
        let flags = self.flags.take(); let plain = matches!(i, I::Arith(Op::Add | Op::Sub | Op::Mul | Op::Div, NK::F, ..) | I::Arith2(..) | I::Both(..) | I::Sum2(..) | I::Half(..) | I::Join(..) | I::Sqrt2(..) | I::Upper2(..) | I::Load2(..) | I::Sums(..) | I::Float(FO::Sqrt, ..) | I::Get2(..));
        if !plain && !matches!(i, I::Put(..) | I::Put2(..)) || i.def().is_some() && i.def() == self.just { self.just = None }
        // a decimal number that is read into its place on the stack and used at once goes through X15 and not through AX
        let float = matches!((i, next), (I::Get(d, ..) | I::Ld(d, _, _, ek::W8), Some(I::Arith(Op::Add | Op::Sub | Op::Mul | Op::Div, NK::F, _, x, y, _) | I::Join(_, x, y))) if x == d || y == d) && i.def().is_some_and(|d| matches!(self.loc[d as usize], L::S(_)) && !self.spot[d as usize]);
        if float { let d = i.def().unwrap(); let m = match i { I::Get(_, x, f) => { let b = self.g(*x, AX); M::B(b, (O_FIELDS + 8 * *f as usize) as i32) } I::Ld(_, p, x, _) => self.place(*p, *x, ek::W8), _ => unreachable!() }; self.a.sse(0xF2, 0x10, X15, m); self.finx(d, X15) } else { self.short(i, next, k, after, flags) }
        self.just = i.def().filter(|d| (plain || float) && matches!(self.loc[*d as usize], L::S(_)) && !self.spot[*d as usize]);
    }
    fn short(&mut self, i: &I, next: Option<&I>, k: u32, after: u32, flags: Option<V>) {
        if let I::Get(d, ..) | I::Ld(d, ..) = i { if self.spot[*d as usize] { return } }
        match i {
            I::Const(d, v) => { let l = self.at(*d); if !matches!(l, L::K(_)) { self.put(l, L::K(*v)) } } I::Mov(d, s) => { let (d, s) = (self.at(*d), self.at(*s)); self.put(d, s) }
            I::Str(d, x) => { let r = self.d(*d); self.a.load(r, M::B(CTX, C_STRS)); self.a.load(r, M::B(r, 8 * *x as i32)); self.fin(*d, r) }
            I::Dup(x, sure) => { let v = self.g(*x, AX); if matches!(self.at(*x), L::K(_)) { return } let end = self.a.label(); self.object(v, *sure, end); self.a.op(0, false, &[0x8B], CX, M::B(v, 0), false); self.a.alu_i(0, false, M::R(CX), 1); self.a.jc(LE, end); self.a.op(0, false, &[0x89], CX, M::B(v, 0), false); self.a.here(end) }
            I::Drop(x, sure) => { if matches!(self.at(*x), L::K(_)) { return } let v = self.g(*x, AX); let (from, end) = self.slow(k, H_END, vec![(L::R(SI), L::R(v))]); self.object(v, *sure, end); self.a.op(0, false, &[0x8B], CX, M::B(v, 0), false); self.a.alu_i(5, false, M::R(CX), 1); self.a.jc(E, from); self.a.jc(LT, end); self.a.op(0, false, &[0x89], CX, M::B(v, 0), false); self.a.here(end) }
            I::Arith(op, NK::F, d, x, y, _) => {
                if *op == Op::Rem { let live = self.keep.get(&k).cloned().unwrap_or_default(); self.save(&live); let (lx, ly) = (self.at(*x), self.at(*y)); self.puts(vec![(L::R(SI), lx), (L::R(DX), ly)]); self.a.mov(DI, CTX); self.a.help(H_REM); self.back(&live); return self.fin(*d, AX) }
                let r = self.dx(*d); let (mut x, mut y) = (*x, *y); if matches!(op, Op::Add | Op::Mul) && self.at(y) == L::X(r) && self.at(x) != L::X(r) { std::mem::swap(&mut x, &mut y) }
                if self.spot[x as usize] { std::mem::swap(&mut x, &mut y) }
                let m = if self.spot[y as usize] { match self.prev { Some(I::Get(_, b, i)) => { let b = self.g(*b, AX); M::B(b, (O_FIELDS + 8 * *i as usize) as i32) } Some(I::Ld(_, p, i, _)) => self.place(*p, *i, ek::W8), _ => unreachable!() } } else if self.at(y) == L::X(r) && self.at(x) != L::X(r) { self.a.fmov(X14, r); M::R(X14) } else { self.mx(y, X14) }; let l = self.at(x); self.put(L::X(r), l); self.a.sse(0xF2, match op { Op::Add => 0x58, Op::Mul => 0x59, Op::Sub => 0x5C, _ => 0x5E }, r, m); self.finx(*d, r)
            }
            I::Arith(op, NK::I(nk), d, x, y, s) => { self.arith(*op, *nk, *d, *x, *y, *s); if *nk == IK::I64 && matches!(op, Op::Add | Op::Sub) && matches!(self.at(*d), L::R(_)) { self.flags = Some(*d) } }
            I::Cmp(op, nk, d, x, y) => { // adding and subtracting compare with zero on the way
                let c = if flags == Some(*x) && *nk == NK::I(IK::I64) && self.at(*y) == L::K(0) { C::One(match op { Op::Eq => E, Op::Ne => NE, Op::Lt => LT, Op::Le => LE, Op::Gt => GT, _ => GE }) } else { self.cmp(*op, *nk, *x, *y) }; if self.fused[*d as usize] { if let Some(I::Br(_, y, n)) = next { self.go(c, *y, *n, after) } } else { self.set(*d, c) } }
            I::Neg(NK::F, d, x, _) => { let l = self.at(*x); self.put(L::R(AX), l); self.a.op(0, true, &[0x0F, 0xBA], 7, M::R(AX), false); self.a.b.push(63); self.fin(*d, AX) }
            I::Neg(NK::I(nk), d, x, s) => { let code = kn(NK::I(*nk)); let l = self.at(*x); self.put(L::R(AX), l); self.a.q(0xF7, 3, M::R(AX)); if nk.signed() { if *nk == IK::I64 { self.stop(T_OVER, O, L::K(0), L::K(0), code, *s) } else { self.fit(AX, *nk, T_OVER, L::K(0), code, *s) } } else { self.stop(T_OVER, NE, L::K(0), L::K(0), code, *s) } self.fin(*d, AX) }
            I::Not(d, x) => { let r = self.g(*x, AX); self.a.test(r); self.set(*d, C::One(E)) }
            I::Conv(a, t, d, x, s) => {
                let code = kn(*a) << 8 | kn(*t); let lx = self.at(*x);
                match (a, t) {
                    (NK::F, NK::F) => { let d = self.at(*d); self.put(d, lx) }
                    (NK::I(a), NK::F) => {
                        let r = self.dx(*d); let g = self.g(*x, AX); if *a == IK::U64 { let (big, end) = (self.a.label(), self.a.label()); self.a.test(g); self.a.jc(8, big); self.a.sse(0, 0x57, r, M::R(r)); self.a.op(0xF2, true, &[0x0F, 0x2A], r, M::R(g), false); self.a.jmp(end); self.a.here(big); self.a.mov(CX, g); self.a.mov(AX, g); self.shift(5, true, AX, 1); self.a.alu_i(4, true, M::R(CX), 1); self.a.alu(1, true, AX, M::R(CX)); self.a.sse(0, 0x57, r, M::R(r)); self.a.op(0xF2, true, &[0x0F, 0x2A], r, M::R(AX), false); self.a.sse(0xF2, 0x58, r, M::R(r)); self.a.here(end) }
                        else { self.a.sse(0, 0x57, r, M::R(r)); self.a.op(0xF2, true, &[0x0F, 0x2A], r, M::R(g), false) } self.finx(*d, r)
                    }
                    (NK::I(a), NK::I(t)) => {
                        let (r0, r1) = (a.range(), t.range()); if r0.0 < r1.0 || r0.1 > r1.1 { let r = self.g(*x, AX); if (*a == IK::U64 && *t == IK::I64) || *t == IK::U64 { self.a.test(r); self.stop(T_CONV, 8, lx, L::K(0), code, *s) } else if *a == IK::U64 && t.signed() { self.a.alu_i(7, true, M::R(r), r1.1 as i32); self.stop(T_CONV, A, lx, L::K(0), code, *s) } else { self.fit(r, *t, T_CONV, lx, code, *s) } } let d = self.at(*d); self.put(d, lx)
                    }
                    (NK::F, NK::I(t)) => {
                        let v = self.x(*x, X15); self.a.op(0xF2, true, &[0x0F, 0x2C], AX, M::R(v), false);
                        match t {
                            IK::I64 => { let ok = self.a.label(); self.a.mov(CX, AX); self.a.alu_i(7, true, M::R(CX), 1); self.a.jc(1, ok); let m = self.a.lit((-9223372036854775808f64).to_bits() as i64); self.a.sse(0x66, 0x2E, v, m); self.stop(T_CONV, P, lx, L::K(0), code, *s); self.stop(T_CONV, NE, lx, L::K(0), code, *s); self.a.here(ok) }
                            IK::U64 => { // the upper half does not fit in a signed number
                                let (big, end) = (self.a.label(), self.a.label()); let top = 9223372036854775808f64.to_bits() as i64; let m = self.a.lit(top); self.a.sse(0x66, 0x2E, v, m); self.stop(T_CONV, P, lx, L::K(0), code, *s); self.a.jc(AE, big); self.a.test(AX); self.stop(T_CONV, 8, lx, L::K(0), code, *s); self.a.jmp(end);
                                self.a.here(big); self.a.fmov(X14, v); let m = self.a.lit(top); self.a.sse(0xF2, 0x5C, X14, m); self.a.op(0xF2, true, &[0x0F, 0x2C], AX, M::R(X14), false); self.a.test(AX); self.stop(T_CONV, 8, lx, L::K(0), code, *s); self.a.op(0, true, &[0x0F, 0xBA], 7, M::R(AX), false); self.a.b.push(63); self.a.here(end) }
                            t => self.fit(AX, *t, T_CONV, lx, code, *s),
                        } self.fin(*d, AX)
                    }
                }
            }
            I::Call(d, f, a) => { let live = self.keep.get(&k).cloned().unwrap_or_default(); self.save(&live); let mv = self.pass(a); self.puts(mv); self.a.b.push(0xE8); self.a.calls.push((self.a.b.len(), *f)); self.a.i32(0); self.result(*d, &live) }
            I::CallV(d, f, a) => { let live = self.keep.get(&k).cloned().unwrap_or_default(); self.save(&live); let mut v = vec![*f]; v.extend(a); let mv = self.pass(&v); self.puts(mv); self.a.op(0, false, &[0x8B], AX, M::B(DI, O_TAG as i32), false); self.a.load(CX, M::B(CTX, C_TABLE)); self.a.op(0, false, &[0xFF], 2, M::I(CX, AX, 3, 0), false); self.result(*d, &live) }
            I::Rt(d, f, a, s) => {
                let live = self.keep.get(&k).cloned().unwrap_or_default(); self.save(&live); for (i, v) in a.iter().enumerate() { let m = M::B(SP, 8 * i as i32); let l = self.at(*v); match l { L::K(k) if k as i32 as i64 != k => { self.a.imm(AX, k); self.a.store(AX, m) } L::S(_) => { self.put(L::R(AX), l); self.a.store(AX, m) } _ => self.write(*v, m, ek::W8) } }
                if let Some((_, h)) = DIRECT.iter().find(|d| d.0 == *f) { self.a.mov(SI, SP); self.a.imm(DX, a.len() as i64); self.a.imm(CX, *s as i64); self.a.mov(DI, CTX); self.a.help(*h) }
                else { self.a.imm(SI, *f as i64); self.a.mov(DX, SP); self.a.imm(CX, a.len() as i64); self.a.imm(8, *s as i64); self.a.mov(DI, CTX); self.a.help(H_RT) } self.a.alu_i(7, true, M::B(CTX, C_TRAP), 0); let o = self.out; self.a.jc(NE, o); self.back(&live); self.fin(*d, AX)
            }
            I::New(d, t, mk, a) => {
                let (from, end) = (self.a.label(), self.a.label()); let live = self.keep.get(&k).cloned().unwrap_or_default(); let ld = self.at(*d); let ls: Vec<L> = a.iter().map(|v| self.at(*v)).collect(); self.late.push(Late::Slow { from, back: end, live, call: H_NEW, a: vec![], buf: ls, extra: vec![(SI, *t as i64), (DX, *mk as i64), (8, a.len() as i64)], to: Some(ld), put: None });
                if a.len() > 14 || without("alloc") { self.a.jmp(from); return self.a.here(end) }
                // take the next free block of this size; only an empty page needs a call
                self.a.load(AX, M::B(CTX, C_NOW + 8 * class(rec_size(a.len())) as i32)); self.a.load(CX, M::B(AX, P_FREE)); self.a.test(CX); self.a.jc(E, from); self.a.sse(0xF2, 0x10, X15, M::B(CX, 0)); self.a.sse(0xF2, 0x11, X15, M::B(AX, P_FREE)); self.a.op(0, false, &[0xFF], 0, M::B(AX, P_USED), false);
                let (h0, h1) = rec_head(a.len(), *t, *mk); for (h, o) in [(h0, 0), (h1, 8)] { self.a.imm(AX, h as i64); self.a.store(AX, M::B(CX, o)) }
                for (i, v) in a.iter().enumerate() { let m = M::B(CX, (O_FIELDS + 8 * i) as i32); match self.at(*v) { L::S(s) => { let q = self.s(s); self.a.load(AX, q); self.a.store(AX, m) } L::K(k) if k as i32 as i64 != k => { self.a.imm(AX, k); self.a.store(AX, m) } _ => self.write(*v, m, ek::W8) } }
                self.put(ld, L::R(CX)); self.a.here(end)
            }
            I::Get(d, x, i) => { let b = self.g(*x, AX); self.read(*d, M::B(b, (O_FIELDS + 8 * *i as usize) as i32), ek::W8) } I::Put(x, i, v) => { let b = self.g(*x, AX); self.write(*v, M::B(b, (O_FIELDS + 8 * *i as usize) as i32), ek::W8) }
            I::Tag(d, x) => { let v = self.g(*x, CX); let (odd, end) = (self.a.label(), self.a.label()); self.a.op(0, false, &[0xF6], 0, M::R(v), true); self.a.b.push(1); self.a.jc(NE, odd); self.a.op(0, false, &[0x8B], AX, M::B(v, O_TAG as i32), false); self.a.jmp(end); self.a.here(odd); self.a.mov(AX, v); self.shift(5, true, AX, 1); self.a.here(end); self.fin(*d, AX) }
            I::Uniq(d, x, sure) => {
                let v = self.g(*x, AX); let (from, back, same) = (self.a.label(), self.a.label(), self.a.label()); let live = self.keep.get(&k).cloned().unwrap_or_default(); let ld = self.at(*d); self.late.push(Late::Slow { from, back, live, call: H_UNIQ, a: vec![(L::R(SI), L::R(v))], buf: vec![], extra: vec![], to: Some(ld), put: None });
                if without("uniq") { self.a.jmp(from) } else { self.object(v, *sure, same); self.a.alu_i(7, false, M::B(v, 0), 1); self.a.jc(NE, from); self.a.here(same); self.put(ld, L::R(v)) } self.a.here(back)
            }
            I::Get2(d, x, f) => { let b = self.g(*x, AX); let r = self.dx(*d); self.a.sse(0x66, 0x10, r, M::B(b, (O_FIELDS + 8 * *f as usize) as i32)); self.pair(*d, r) }
            I::Put2(x, f, v) => { let r = self.y(*v, X15); let b = self.g(*x, AX); self.a.sse(0x66, 0x11, r, M::B(b, (O_FIELDS + 8 * *f as usize) as i32)) }
            I::Arith2(op, d, x, y) => {
                let r = self.dx(*d); let (mut x, mut y) = (*x, *y); if matches!(op, Op::Add | Op::Mul) && (self.at(y) == L::X(r) && self.at(x) != L::X(r) || matches!(self.at(x), L::KK(_))) { std::mem::swap(&mut x, &mut y) }
                let q = if self.at(y) == L::X(r) && self.at(x) != L::X(r) { self.a.fmov(X14, r); X14 } else if let L::KK(k) = self.at(y) { let m = self.a.lit2(k); let l = self.y(x, r); self.a.fmov(r, l); self.a.sse(0x66, pd(*op), r, m); return self.pair(*d, r) } else { self.y(y, X14) }; let l = self.y(x, r); self.a.fmov(r, l); self.a.sse(0x66, pd(*op), r, M::R(q)); self.pair(*d, r)
            }
            I::Both(d, _) if matches!(self.at(*d), L::KK(_)) => {}
            I::Both(d, x) => { let r = self.dx(*d); let m = self.mx(*x, X14); self.a.sse(0xF2, 0x12, r, m); self.pair(*d, r) }
            I::Upper2(d, v) => { let s = self.y(*v, X14); let r = self.dx(*d); self.a.op(0x66, false, &[0x0F, 0x70], r, M::R(s), false); self.a.b.push(0xEE); self.pair(*d, r) }
            I::Sum2(d, v) => { let s = self.y(*v, X14); let r = self.dx(*d); let t = if r == s { X14 } else { r }; self.a.op(0x66, false, &[0x0F, 0x70], t, M::R(s), false); self.a.b.push(0xEE); self.a.sse(0xF2, 0x58, r, M::R(if r == s { t } else { s })); self.finx(*d, r) }
            I::Join(d, x, y) => { let r = self.dx(*d); let y = if self.at(*y) == L::X(r) && self.at(*x) != L::X(r) { self.a.fmov(X14, r); L::X(X14) } else { self.at(*y) }; let l = self.at(*x); self.put(L::X(r), l); match y { L::X(q) => self.a.sse(0x66, 0x14, r, M::R(q)), L::S(s) => { let m = self.s(s); self.a.sse(0x66, 0x16, r, m) } L::K(k) => { let m = self.a.lit(k); self.a.sse(0x66, 0x16, r, m) } l => { self.put(L::X(X14), l); self.a.sse(0x66, 0x14, r, M::R(X14)) } } self.pair(*d, r) }
            I::Load2(d, x, f, y, g) => { let r = self.dx(*d); for (code, x, f) in [(0x10, x, f), (0x16, y, g)] { let b = self.g(*x, AX); self.a.sse(if code == 0x10 { 0xF2 } else { 0x66 }, code, r, M::B(b, (O_FIELDS + 8 * *f as usize) as i32)) } self.pair(*d, r) }
            I::Sums(d, x, y) => { let r = self.dx(*d); let y = if self.at(*y) == L::X(r) && self.at(*x) != L::X(r) { self.a.fmov(X14, r); X14 } else { self.y(*y, X14) }; let l = self.y(*x, r); self.a.fmov(r, l); self.a.sse(0x66, 0x7C, r, M::R(y)); self.pair(*d, r) }
            I::Sqrt2(d, x) => { let s = self.y(*x, X14); let r = self.dx(*d); self.a.sse(0x66, 0x51, r, M::R(s)); self.pair(*d, r) }
            I::Half(d, v, up) => { let s = self.y(*v, X14); let r = self.dx(*d); if *up { self.a.op(0x66, false, &[0x0F, 0x70], r, M::R(s), false); self.a.b.push(0xEE) } else { self.a.fmov(r, s) } self.finx(*d, r) }
            I::Cap(d, x) => { let b = self.g(*x, AX); self.read(*d, M::B(b, O_CAP as i32), ek::W8) } I::SetLen(x, n) => { let b = self.g(*x, AX); self.write(*n, M::B(b, O_LEN as i32), ek::W8) }
            I::Own(d, x, p, i, sure) => {
                let v = self.g(*x, AX); let (from, back, same) = (self.a.label(), self.a.label(), self.a.label()); let live = self.keep.get(&k).cloned().unwrap_or_default(); let ld = self.at(*d); self.late.push(Late::Slow { from, back, live, call: H_UNIQ, a: vec![(L::R(SI), L::R(v))], buf: vec![], extra: vec![], to: Some(ld), put: Some((*p, *i)) });
                if without("uniq") { self.a.jmp(from) } else { self.object(v, *sure, same); self.a.alu_i(7, false, M::B(v, 0), 1); self.a.jc(NE, from); self.a.here(same); self.put(ld, L::R(v)) } self.a.here(back)
            }
            I::Len(d, x) => { let b = self.g(*x, AX); self.read(*d, M::B(b, O_LEN as i32), ek::W8) } I::Ptr(d, x) => { let b = self.g(*x, AX); self.read(*d, M::B(b, O_PTR as i32), ek::W8) }
            I::Chk(x, n, s) => { let c = self.cmp(Op::Ge, NK::I(IK::U64), *x, *n); let C::One(c) = c else { unreachable!() }; let (lx, ln) = (self.at(*x), self.at(*n)); self.stop(T_RANGE, c, lx, ln, 0, *s) }
            I::Ld(d, p, i, e) => { let m = self.place(*p, *i, *e); self.read(*d, m, *e) } I::St(p, i, v, e) => { let m = self.place(*p, *i, *e); self.write(*v, m, *e) }
            I::Push(l, v, e) => {
                let b = self.g(*l, AX); let lv = self.at(*v); let (from, end) = self.slow(k, H_PUSH, vec![(L::R(SI), L::R(b)), (L::R(DX), lv)]); if without("push") { self.a.jmp(from); return self.a.here(end) }
                self.a.load(CX, M::B(b, O_LEN as i32)); self.a.alu(7, true, CX, M::B(b, O_CAP as i32)); self.a.jc(AE, from); self.a.q(0xFF, 0, M::B(b, O_LEN as i32)); self.a.load(AX, M::B(b, O_PTR as i32)); self.write(*v, M::I(AX, CX, width(*e).trailing_zeros() as u8, 0), *e); self.a.here(end)
            }
            I::Bits(o, nk, d, x, y) => {
                let n = nk.bits(); let half = n == 32; let w = !half;
                let r = match o {
                    BO::Shl | BO::Shr => {
                        let r = self.d(*d); let left = *o == BO::Shl; let code = if left { 4 } else if nk.signed() { 7 } else { 5 }; let w = !left || w; // to the right it is a full number already
                        if let L::K(c) = self.at(*y) { let l = self.at(*x); self.put(L::R(r), l); self.shift(code, w, r, (c & (n as i64 - 1)) as u8) } else { let r = if self.at(*y) == L::R(r) && self.at(*x) != L::R(r) { AX } else { r }; let (lx, ly) = (self.at(*x), self.at(*y)); self.put(L::R(CX), ly); if n < 64 { self.a.alu_i(4, false, M::R(CX), n as i32 - 1) } if let L::S(_) = lx { let L::S(s) = lx else { unreachable!() }; let m = self.s(s); self.a.load(r, m) } else { self.put(L::R(r), lx) } self.a.op(0, w, &[0xD3], code, M::R(r), false); if r == AX && self.d(*d) != AX { let e = self.d(*d); if left && n < 64 && *nk != IK::U32 { self.wide(e, AX, *nk) } else { self.a.mov(e, AX) } return self.fin(*d, e) } } r
                    }
                    BO::Mul if self.small(*y).is_some() && matches!(self.at(*x), L::R(_)) => { let (r, L::R(a), Some(v)) = (self.d(*d), self.at(*x), self.small(*y)) else { unreachable!() }; self.a.op(0, w, &[0x69], r, M::R(a), false); self.a.i32(v); r }
                    BO::Mul => self.two(*d, *x, *y, true, |g, r, m| match m { Ok(v) => { g.a.op(0, w, &[0x69], r, M::R(r), false); g.a.i32(v) } Err(m) => g.a.op(0, w, &[0x0F, 0xAF], r, m, false) }),
                    BO::Add | BO::Step if matches!((self.at(*x), self.at(*d), self.small(*y)), (L::R(a), L::R(b), Some(_)) if a != b) && w => { let (r, L::R(a), Some(v)) = (self.d(*d), self.at(*x), self.small(*y)) else { unreachable!() }; self.a.q(0x8D, r, M::B(a, v)); r }
                    o => { let c = match o { BO::And => 4, BO::Or => 1, BO::Xor => 6, BO::Sub => 5, _ => 0 }; self.two(*d, *x, *y, *o != BO::Sub, |g, r, m| match m { Ok(v) => g.a.alu_i(c, w || c == 4 || c == 1 || c == 6, M::R(r), v), Err(m) => g.a.alu(c, w || c == 4 || c == 1 || c == 6, r, m) }) }
                };
                if !matches!(o, BO::And | BO::Or | BO::Xor | BO::Shr) && n < 64 && *nk != IK::U32 { self.wide(r, r, *nk) } self.fin(*d, r)
            }
            I::Float(o, d, x) => { let r = self.dx(*d); let m = self.mx(*x, X14); match o { FO::Sqrt => self.a.sse(0xF2, 0x51, r, m), o => { let s = match m { M::R(s) => s, m => { self.a.sse(0xF2, 0x10, X14, m); X14 } }; self.a.op(0x66, false, &[0x0F, 0x3A, 0x0B], r, M::R(s), false); self.a.b.push(if *o == FO::Floor { 9 } else { 10 }) } } self.finx(*d, r) }
            I::Switch(x, lo, to, no) => {
                let l = self.at(*x); self.put(L::R(AX), l); if *lo != 0 { match i32::try_from(*lo) { Ok(v) => self.a.alu_i(5, true, M::R(AX), v), _ => { self.a.imm(CX, *lo); self.a.alu(5, true, AX, M::R(CX)) } } } self.a.alu_i(7, true, M::R(AX), to.len() as i32); let n = self.blk[self.to[*no as usize] as usize]; self.a.jc(AE, n);
                // a table of distances right here, behind a jump that never falls through
                let table = self.a.label(); self.a.b.extend([0x48, 0x8D, 0x0D]); self.a.fix.push((self.a.b.len(), table)); self.a.i32(0); self.a.op(0, true, &[0x63], AX, M::I(CX, AX, 2, 0), false); self.a.alu(0, true, AX, M::R(CX)); self.a.b.extend([0xFF, 0xE0]); self.a.here(table); let base = self.a.b.len();
                for t in to { self.a.tables.push((self.a.b.len(), base, self.blk[self.to[*t as usize] as usize])); self.a.i32(0) }
            }
            I::Pack(p) => self.pack(p, k),
            I::Out(i, v) => self.write(*v, M::B(CTX, C_OUT + 8 * *i as i32), ek::W8), I::In(d, i) => self.read(*d, M::B(CTX, C_OUT + 8 * *i as i32), ek::W8),
            I::Poll => { let (from, back) = (self.a.label(), self.a.label()); let live = self.keep.get(&k).cloned().unwrap_or_default(); self.late.push(Late::Slow { from, back, live, call: H_POKE, a: vec![], buf: vec![], extra: vec![(SI, 0)], to: None, put: None }); self.a.op(0, false, &[0x80], 7, M::B(CTX, C_POKE), false); self.a.b.push(0); self.a.jc(NE, from); self.a.here(back) }
            I::Jmp(t) => { let t = self.to[*t as usize]; if t != after { let l = self.blk[t as usize]; self.a.jmp(l) } }
            I::Br(x, y, n) => { if self.fused[*x as usize] { return } match self.at(*x) { L::R(r) => self.a.test(r), l => { self.put(L::R(AX), l); self.a.test(AX) } } self.go(C::One(NE), *y, *n, after) }
            I::Ret(v) => { let l = self.at(*v); self.put(L::R(AX), l); self.a.alu_i(0, true, M::R(SP), self.frame); for r in self.saved.clone().into_iter().rev() { pop(self.a, r) } self.a.b.push(0xC3) }
            I::At(..) | I::AtPut(..) => unreachable!("taken apart by the optimizer"),
        }
    }
    /// Two pairs of numbers in every turn. When a place would be outside, two lists are one, or little is to do, the ordinary loop does it all.
    fn pack(&mut self, p: &Pack, k: u32) {
        let live = self.keep.get(&k).cloned().unwrap_or_default(); self.save(&live); let all: Vec<V> = p.args.iter().copied().chain([p.from, p.to]).collect(); for (i, v) in all.iter().enumerate() { let l = self.at(*v); let m = M::B(SP, 8 * i as i32); match l { L::R(r) => self.a.store(r, m), l => { self.put(L::R(AX), l); self.a.store(AX, m) } } }
        let word = |i: usize| M::B(SP, 8 * i as i32); let n = p.args.len(); let (no, top) = (self.a.label(), self.a.label()); self.a.load(AX, word(n)); self.a.load(11, word(n + 1));
        for (b, len) in &p.inside { self.a.mov(DX, AX); if let Some(b) = b { self.a.alu(0, true, DX, word(*b as usize)); self.a.jc(O, no) } self.a.test(DX); self.a.jc(8, no); self.a.mov(DX, 11); if let Some(b) = b { self.a.alu(0, true, DX, word(*b as usize)); self.a.jc(O, no) } self.a.alu(7, true, DX, word(*len as usize)); self.a.jc(GT, no) }
        for (a, b) in &p.apart { self.a.load(DX, word(*a as usize)); self.a.alu(7, true, DX, word(*b as usize)); self.a.jc(E, no) }
        // the last few turns always stay for the ordinary loop, so it ends as it always does
        self.a.alu_i(5, true, M::R(11), 4); self.a.jc(O, no); self.a.alu(7, true, AX, M::R(11)); self.a.jc(GE, no);
        let regs = [DI, SI, DX, 8, 9, 10]; let mut spots: Vec<(u8, Option<u8>)> = vec![]; let mut spot = |g: &mut Self, q: u8, at: Option<u8>| match spots.iter().position(|s| *s == (q, at)) { Some(i) => regs[i], None => { spots.push((q, at)); let r = regs[spots.len() - 1]; g.a.load(r, word(q as usize)); if let Some(at) = at { g.a.load(CX, word(at as usize)); g.a.q(0x8D, r, M::I(r, CX, 3, 0)) } r } };
        let mut steps: Vec<(u8, u8)> = vec![]; for s in &p.steps { match s { PS::Load(q, at) | PS::Store(q, at, _) => steps.push((spot(self, *q, *at), 0)), _ => steps.push((0, 0)) } }
        // numbers from outside fill both halves of a register
        let mut wide: Vec<(u8, u8)> = vec![]; let mut last = vec![0usize; p.steps.len()]; for (i, s) in p.steps.iter().enumerate() { let mut see = |v: &PV| match v { PV::T(t) => last[*t as usize] = i, PV::A(a) => if !wide.iter().any(|w| w.0 == *a) { wide.push((*a, 15 - wide.len() as u8)) } }; match s { PS::Store(_, _, v) | PS::Sqrt(v) => see(v), PS::Op(_, a, b) => { see(a); see(b) } _ => {} } }
        let plan = |lanes: u8| -> Option<Vec<u8>> { let mut free: Vec<u8> = (0..(14 - wide.len() as u8) / lanes).rev().collect(); let mut at = vec![0u8; p.steps.len()]; for (i, s) in p.steps.iter().enumerate() { if !matches!(s, PS::Store(..)) { at[i] = free.pop()? } for t in 0..i { if last[t] == i && !matches!(p.steps[t], PS::Store(..)) { free.push(at[t]) } } } Some(at) };
        let Some((lanes, at)) = (if wide.len() > 10 { None } else { plan(2).map(|a| (2u8, a)).or_else(|| plan(1).map(|a| (1, a))) }) else { self.a.here(no); self.a.load(AX, word(n)); self.back(&live); return self.fin(p.d, AX) };
        for (a, r) in &wide { self.a.sse(0xF2, 0x10, *r, word(*a as usize)); self.a.sse(0x66, 0x14, *r, M::R(*r)) } let tmp = 15 - wide.len() as u8;
        // four numbers in a register where the processor can: up to 16 in one turn, then 4 in one turn, then the last few in the
        // ordinary loop. A number from a list that is used once, before anything is written, needs no register.
        let mut from: Vec<Option<usize>> = vec![None; p.steps.len()]; let mut used = vec![0u8; p.steps.len()]; for s in &p.steps { let mut see = |v: &PV| if let PV::T(t) = v { used[*t as usize] += 1 }; match s { PS::Store(_, _, v) | PS::Sqrt(v) => see(v), PS::Op(_, a, b) => { see(a); see(b) } _ => {} } }
        let mut turned = vec![false; p.steps.len()]; for (i, s) in p.steps.iter().enumerate() { if let PS::Op(op, a, b) = s { let ok = |v: &PV| if let PV::T(t) = v { let t = *t as usize; (matches!(p.steps[t], PS::Load(..)) && used[t] == 1 && !p.steps[t..i].iter().any(|s| matches!(s, PS::Store(..)))).then_some(t) } else { None }; if let Some(t) = ok(b) { from[i] = Some(t) } else if matches!(op, Op::Add | Op::Mul) { if let Some(t) = ok(a) { from[i] = Some(t); turned[i] = true } } } }
        let gone: Vec<bool> = (0..p.steps.len()).map(|t| from.contains(&Some(t))).collect();
        let broad = |lanes: u8| -> Option<Vec<u8>> { let mut free: Vec<u8> = (0..(15 - wide.len() as u8) / lanes).rev().collect(); let mut at = vec![0u8; p.steps.len()]; for (i, s) in p.steps.iter().enumerate() { for t in 0..i { if last[t] == i && !gone[t] && !matches!(p.steps[t], PS::Store(..)) { free.push(at[t]) } } if !matches!(s, PS::Store(..)) && !gone[i] { at[i] = free.pop()? } } Some(at) };
        let narrow = self.a.label(); self.a.op(0, false, &[0xF6], 0, M::B(CTX, C_AVX), false); self.a.b.push(1); self.a.jc(E, narrow); let plans: Vec<(u8, Vec<u8>)> = [4u8, 2, 1].into_iter().filter_map(|l| Some((l, broad(l)?))).collect(); let plans = match plans.len() { 0 => vec![], 1 => plans, _ => vec![plans[0].clone(), plans[plans.len() - 1].clone()] };
        if plans.is_empty() { self.a.jmp(narrow) } else { for (_, r) in &wide { self.a.vex(3, 0x18, *r, *r, M::R(*r)); self.a.b.push(1) } let clean = self.a.label();
        for (lanes, at) in &plans { let lanes = *lanes; let next = self.a.label(); let four = self.a.label(); let turn = 4 * lanes as i32; let regs = |v: &PV, l: u8| match v { PV::T(t) => at[*t as usize] * lanes + l, PV::A(a) => wide.iter().find(|w| w.0 == *a).unwrap().1 }; let more = if lanes == 1 { 0 } else { turn - 4 };
        self.a.mov(CX, 11); if more > 0 { self.a.alu_i(5, true, M::R(CX), more); self.a.jc(O, next) } self.a.alu(7, true, AX, M::R(CX)); self.a.jc(GE, next); self.a.align(32); self.a.here(four);
        for (i, s) in p.steps.iter().enumerate() { for l in 0..lanes { let d = at[i] * lanes + l; let m = M::I(steps[i].0, AX, 3, 32 * l as i32);
            match s { PS::Load(..) if gone[i] => {} PS::Op(op, x, y) if from[i].is_some() => { let m = M::I(steps[from[i].unwrap()].0, AX, 3, 32 * l as i32); self.a.vex(1, match op { Op::Add => 0x58, Op::Mul => 0x59, Op::Sub => 0x5C, _ => 0x5E }, d, regs(if turned[i] { y } else { x }, l), m) } PS::Load(..) => self.a.vex(1, 0x10, d, 0, m), PS::Store(_, _, v) => self.a.vex(1, 0x11, regs(v, l), 0, m), PS::Sqrt(v) => self.a.vex(1, 0x51, d, 0, M::R(regs(v, l))), PS::Op(op, x, y) => self.a.vex(1, match op { Op::Add => 0x58, Op::Mul => 0x59, Op::Sub => 0x5C, _ => 0x5E }, d, regs(x, l), M::R(regs(y, l))) }
        } }
        self.a.alu_i(0, true, M::R(AX), turn); self.a.alu(7, true, AX, M::R(CX)); self.a.jc(LT, four); self.a.here(next) }
        self.a.here(clean); self.a.b.extend([0xC5, 0xF8, 0x77]); self.a.alu(7, true, AX, M::R(11)); self.a.jc(GE, no) } self.a.here(narrow);
        self.a.align(16); self.a.here(top);
        for (i, s) in p.steps.iter().enumerate() { for l in 0..lanes {
            let reg = |v: &PV| match v { PV::T(t) => at[*t as usize] * lanes + l, PV::A(a) => wide.iter().find(|w| w.0 == *a).unwrap().1 }; let d = at[i] * lanes + l; let m = M::I(steps[i].0, AX, 3, 16 * l as i32);
            match s { PS::Load(..) => self.a.sse(0x66, 0x10, d, m), PS::Store(_, _, v) => self.a.sse(0x66, 0x11, reg(v), m), PS::Sqrt(v) => self.a.sse(0x66, 0x51, d, M::R(reg(v))), PS::Op(op, x, y) => { let (x, mut y) = (reg(x), reg(y)); if y == d && x != d { self.a.fmov(tmp, y); y = tmp } self.a.fmov(d, x); self.a.sse(0x66, match op { Op::Add => 0x58, Op::Mul => 0x59, Op::Sub => 0x5C, _ => 0x5E }, d, M::R(y)) } }
        } }
        self.a.alu_i(0, true, M::R(AX), 2 * lanes as i32); self.a.alu(7, true, AX, M::R(11)); self.a.jc(LT, top); self.a.here(no); self.back(&live); self.fin(p.d, AX)
    }
    /// After a call: a set carry flag says that the program is stopping.
    fn result(&mut self, d: V, live: &[(L, u32)]) { let o = self.out; self.a.jc(B, o); self.back(live); self.fin(d, AX) }
    fn read(&mut self, d: V, m: M, e: u8) { if e == ek::W8 { if let L::X(r) = self.at(d) { return self.a.sse(0xF2, 0x10, r, m) } } let r = self.d(d); match e { ek::W8 => self.a.load(r, m), ek::U8 => self.a.op(0, false, &[0x0F, 0xB6], r, m, false), ek::I8 => self.a.op(0, true, &[0x0F, 0xBE], r, m, false), ek::U16 => self.a.op(0, false, &[0x0F, 0xB7], r, m, false), ek::I16 => self.a.op(0, true, &[0x0F, 0xBF], r, m, false), ek::U32 => self.a.op(0, false, &[0x8B], r, m, false), _ => self.a.op(0, true, &[0x63], r, m, false) } self.fin(d, r) }
    /// Goes to `no` when the value is no object.
    fn object(&mut self, v: u8, sure: bool, no: u32) { if sure { return } self.a.op(0, false, &[0xF6], 0, M::R(v), true); self.a.b.push(1); self.a.jc(NE, no); self.a.test(v); self.a.jc(E, no) }
}
fn pd(op: Op) -> u8 { match op { Op::Add => 0x58, Op::Mul => 0x59, Op::Sub => 0x5C, _ => 0x5E } }
/// Dividing by `d` (more than 1) is multiplying with this and shifting (Hacker's Delight, 10-1).
fn magic(d: i64) -> (i64, u8) {
    let two = 1u64 << 63; let ad = d as u64; let anc = two - 1 - two % ad; let mut p = 63u32; let (mut q1, mut r1) = (two / anc, two % anc); let (mut q2, mut r2) = (two / ad, two % ad);
    loop { p += 1; q1 = q1.wrapping_mul(2); r1 *= 2; if r1 >= anc { q1 += 1; r1 -= anc } q2 = q2.wrapping_mul(2); r2 *= 2; if r2 >= ad { q2 += 1; r2 -= ad } let delta = ad - r2; if !(q1 < delta || q1 == delta && r1 == 0) { break } } ((q2 + 1) as i64, (p - 64) as u8)
}
/// The order of the blocks in memory: loops stay together and the usual way goes straight on.
fn line(f: &IFn, s: &Shape) -> Vec<u32> {
    let n = f.blocks.len(); let mut o = vec![]; let mut done = vec![false; n]; let mut wait: Vec<u32> = vec![0];
    while let Some(k) = (0..wait.len()).max_by_key(|k| (s.depth[wait[*k] as usize], *k)) { let mut b = wait.swap_remove(k); while !done[b as usize] { done[b as usize] = true; o.push(b); let mut t: Vec<u32> = f.blocks[b as usize].last().unwrap().next().into_iter().filter(|t| !done[*t as usize]).collect(); if t.is_empty() { break } t.sort_by_key(|t| s.depth[*t as usize]); b = t.pop().unwrap(); wait.extend(t) } } o
}
