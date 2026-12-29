//! The same register code for the browser: one WebAssembly module with the functions of the program. The runtime is a
//! second module; both share one memory. Numbers, lists and fields are handled right here, everything else asks the runtime.
use crate::{ast::Op, ir::*, opt::{NONE, Shape}, rt::IK};
use zurvan_core::{O_CAP, O_FIELDS, O_LEN, O_PTR, O_TAG, ek, width};

fn leb(o: &mut Vec<u8>, mut v: u64) { loop { let b = (v & 127) as u8; v >>= 7; if v == 0 { return o.push(b) } o.push(b | 128) } }
fn sleb(o: &mut Vec<u8>, mut v: i64) { loop { let b = (v & 127) as u8; v >>= 7; if v == 0 && b & 64 == 0 || v == -1 && b & 64 != 0 { return o.push(b) } o.push(b | 128) } }
fn name(o: &mut Vec<u8>, s: &str) { leb(o, s.len() as u64); o.extend(s.as_bytes()) }
fn section(o: &mut Vec<u8>, id: u8, body: Vec<u8>) { o.push(id); leb(o, body.len() as u64); o.extend(body) }
const I32: u8 = 0x7F; const I64: u8 = 0x7E; const F64: u8 = 0x7C; const EMPTY: u8 = 0x40;
/// What the runtime gives, with its parameters and whether there is a result. The order is the number of the function.
const GIVEN: &[(&str, &[u8], bool)] = &[("z_rt", &[I32, I32, I32], true), ("z_new", &[I32, I64, I32], true), ("z_end", &[I64], false), ("z_uniq", &[I64], true), ("z_push", &[I64, I64], false), ("z_trap", &[I32, I64, I64, I32, I32], false), ("z_rem", &[I64, I64], true), ("z_mul", &[I32, I64, I64, I32], true), ("z_f2i", &[I32, I64, I32], true)];
const RT: u32 = 0; const NEW: u32 = 1; const END: u32 = 2; const UNIQ: u32 = 3; const PUSH: u32 = 4; const TRAP: u32 = 5; const REM: u32 = 6; const MUL: u32 = 7; const F2I: u32 = 8;
// globals: where the task, the texts and the room for arguments are
const G_CTX: u64 = 0; const G_STRS: u64 = 1; const G_BUF: u64 = 2;
pub const T_RANGE: i32 = 0; pub const T_OVER: i32 = 1; pub const T_ZERO: i32 = 2; pub const T_CONV: i32 = 3;
const OUT: u32 = 24;

/// The module, and the names of the built-in functions in the order in which the module numbers them.
pub fn compile(p: &IProg, keep: &[bool]) -> Result<(Vec<u8>, Vec<u16>), String> {
    let mut at = vec![NONE; p.fns.len()]; let mut n = GIVEN.len() as u32; for (i, k) in keep.iter().enumerate() { if *k { at[i] = n; n += 1 } }
    let most = p.fns.iter().zip(keep).filter(|x| *x.1).map(|x| x.0.params).max().unwrap_or(0).max(9); let mut used: Vec<u16> = vec![]; let mut bodies = vec![];
    for (i, f) in p.fns.iter().enumerate() { if !keep[i] { continue } let mut c = f.clone(); c.blocks.iter_mut().flatten().for_each(|i| if let I::Rt(_, g, ..) = i { let k = used.iter().position(|x| x == g).unwrap_or_else(|| { used.push(*g); used.len() - 1 }); *g = k as u16 }); bodies.push(Gen::new(&c, &at).run()) }
    // types: one for every number of parameters, then those of the runtime
    let mut t = vec![]; leb(&mut t, (most as usize + 1 + GIVEN.len() + 1) as u64); for k in 0..=most { t.push(0x60); leb(&mut t, k as u64); t.extend(vec![I64; k as usize]); t.extend([1, I64]) } for g in GIVEN { t.push(0x60); leb(&mut t, g.1.len() as u64); t.extend(g.1); if g.2 { t.extend([1, I64]) } else { t.push(0) } } t.extend([0x60, 3, I32, I32, I32, 1, I64]);
    let mut im = vec![]; leb(&mut im, GIVEN.len() as u64 + 4); for (i, g) in GIVEN.iter().enumerate() { name(&mut im, "z"); name(&mut im, g.0); im.push(0); leb(&mut im, (most as usize + 1 + i) as u64) } name(&mut im, "z"); name(&mut im, "memory"); im.extend([2, 0, 1]); for g in ["ctx", "strs", "buf"] { name(&mut im, "z"); name(&mut im, g); im.extend([3, I32, 0]) }
    let mut fs = vec![]; leb(&mut fs, bodies.len() as u64 + 1); for (i, f) in p.fns.iter().enumerate() { if keep[i] { leb(&mut fs, f.params as u64) } } leb(&mut fs, (most as usize + 1 + GIVEN.len()) as u64);
    let mut tb = vec![1, 0x70, 0]; leb(&mut tb, p.fns.len() as u64 + 1); let mut ex = vec![1]; name(&mut ex, "enter"); ex.push(0); leb(&mut ex, n as u64);
    // every function has its own number in the table
    let live: Vec<usize> = (0..p.fns.len()).filter(|i| keep[*i]).collect(); let mut el = vec![]; leb(&mut el, live.len() as u64); for i in live { el.extend([0, 0x41]); sleb(&mut el, i as i64); el.extend([0x0B, 1]); leb(&mut el, at[i] as u64) }
    // the way in for the runtime: function, place of the arguments, how many
    let mut e = vec![0u8]; for k in 0..=most.min(20) { e.extend([0x20, 2, 0x41]); sleb(&mut e, k as i64); e.extend([0x46, 0x04, EMPTY]); for j in 0..k { e.extend([0x20, 1, 0x29, 3]); leb(&mut e, 8 * j as u64) } e.extend([0x20, 0, 0x11]); leb(&mut e, k as u64); e.push(0); e.extend([0x0F, 0x0B]) } e.extend([0x00, 0x0B]); bodies.push(e);
    let mut cd = vec![]; leb(&mut cd, bodies.len() as u64); for b in bodies { leb(&mut cd, b.len() as u64); cd.extend(b) }
    let mut o = b"\0asm\x01\0\0\0".to_vec(); for (id, b) in [(1, t), (2, im), (3, fs), (4, tb), (7, ex), (9, el), (10, cd)] { section(&mut o, id, b) } Ok((o, used))
}

struct Gen<'a> { f: &'a IFn, at: &'a [u32], o: Vec<u8>, s: Shape, float: Vec<bool>, konst: Vec<Option<i64>>, kids: Vec<Vec<u32>>, join: Vec<bool>, head: Vec<bool>, idom: Vec<u32>, extra: u32 }
/// Where a jump can go: to the end of a block or to the start of a loop.
#[derive(Clone, Copy, PartialEq)] enum To { After(u32), Again(u32), Other }
impl<'a> Gen<'a> {
    fn new(f: &'a IFn, at: &'a [u32]) -> Self {
        let n = f.regs as usize; let (mut i, mut d) = (vec![0i32; n], vec![0; n]); let mut konst = vec![None; n]; let mut defs = vec![0; n]; for p in 0..f.params as usize { defs[p] = 1; i[p] += 1000 }
        for x in f.blocks.iter().flatten() { let mut fl = |v: V| d[v as usize] += 1; let mut it = |v: V| i[v as usize] += 1; if let Some(v) = x.def() { defs[v as usize] += 1 } if let I::Const(v, k) = x { konst[*v as usize] = Some(*k) }
            match x { I::Arith(_, NK::F, a, b, c, _) => { fl(*a); fl(*b); fl(*c) } I::Cmp(_, NK::F, a, b, c) => { it(*a); fl(*b); fl(*c) } I::Neg(NK::F, a, b, _) | I::Float(_, a, b) => { fl(*a); fl(*b) } I::Conv(a, t, d2, x, _) => { if *a == NK::F { fl(*x) } else { it(*x) } if *t == NK::F { fl(*d2) } else { it(*d2) } }
                I::Mov(..) | I::Const(..) => {} I::Get(_, x, _) => it(*x), I::Ld(_, p, x, _) => { it(*p); it(*x) } I::St(p, x, _, _) => { it(*p); it(*x) } I::Put(x, ..) => it(*x), x => { x.uses(&mut it); if let Some(v) = x.def() { it(v) } } } }
        for v in 0..n { if defs[v] != 1 { konst[v] = None } }
        // copies are mostly of the same kind
        let mut float: Vec<bool> = (0..n).map(|v| d[v] > i[v]).collect(); for _ in 0..3 { for x in f.blocks.iter().flatten() { if let I::Mov(a, b) = x { let (a, b) = (*a as usize, *b as usize); if i[a] + d[a] == 0 { float[a] = float[b] } else if i[b] + d[b] == 0 { float[b] = float[a] } } } }
        let s = Shape::new(&f.blocks); let nb = f.blocks.len(); let idom = s.idom().to_vec(); let mut kids = vec![vec![]; nb]; for b in 1..nb { kids[idom[b] as usize].push(b as u32) }
        // a block that several ways lead to, not counting the ways back of loops
        let head: Vec<bool> = (0..nb).map(|b| s.preds[b].iter().any(|p| s.dom(b as u32, *p))).collect(); let join = (0..nb).map(|b| s.preds[b].iter().filter(|p| !s.dom(b as u32, **p)).count() > 1).collect();
        Gen { f, at, o: vec![], s, float, konst, kids, join, head, idom, extra: f.regs }
    }
    fn b(&mut self, b: &[u8]) { self.o.extend(b) }
    fn i32(&mut self, v: i32) { self.o.push(0x41); sleb(&mut self.o, v as i64) }
    fn i64(&mut self, v: i64) { self.o.push(0x42); sleb(&mut self.o, v) }
    fn raw_get(&mut self, l: u32) { self.o.push(0x20); leb(&mut self.o, l as u64) }
    fn raw_set(&mut self, l: u32) { self.o.push(0x21); leb(&mut self.o, l as u64) }
    /// Puts a value on the stack as a whole number, as a decimal number, as an address.
    fn g(&mut self, v: V) { if let Some(k) = self.konst[v as usize] { return self.i64(k) } self.raw_get(v); if self.float[v as usize] { self.b(&[0xBD]) } }
    fn x(&mut self, v: V) { if let Some(k) = self.konst[v as usize] { self.o.push(0x44); return self.o.extend(k.to_le_bytes()) } self.raw_get(v); if !self.float[v as usize] { self.b(&[0xBF]) } }
    fn p(&mut self, v: V) { self.g(v); self.b(&[0xA7]) }
    fn set(&mut self, v: V) { if self.float[v as usize] { self.b(&[0xBF]) } self.raw_set(v) }
    fn setx(&mut self, v: V) { if !self.float[v as usize] { self.b(&[0xBD]) } self.raw_set(v) }
    fn call(&mut self, f: u32) { self.o.push(0x10); leb(&mut self.o, f as u64) }
    /// A load or store: code, log2 of the width, distance.
    fn mem(&mut self, code: u8, al: u8, off: u32) { self.b(&[code, al]); leb(&mut self.o, off as u64) }
    fn global(&mut self, g: u64) { self.o.push(0x23); leb(&mut self.o, g) }
    /// Stops the function when the number on the stack is not zero.
    fn stop(&mut self, why: i32, x: Option<V>, y: Option<V>, k: i32, s: Site) { self.b(&[0x04, EMPTY]); self.i32(why); for v in [x, y] { match v { Some(v) => self.g(v), None => self.i64(0) } } self.i32(k); self.i32(s as i32); self.call(TRAP); self.i64(0); self.b(&[0x0F, 0x0B]) }
    fn check(&mut self) { self.global(G_CTX); self.mem(0x29, 3, 0); self.b(&[0x50, 0x45, 0x04, EMPTY]); self.i64(0); self.b(&[0x0F, 0x0B]) }
    fn args(&mut self, a: &[V]) { for (i, v) in a.iter().enumerate() { self.global(G_BUF); self.g(*v); self.mem(0x37, 3, 8 * i as u32) } }

    fn run(mut self) -> Vec<u8> {
        // every edge that goes back must go to a block that is passed anyway; otherwise the shape cannot be written with blocks and loops
        let plain = (0..self.f.blocks.len()).all(|b| self.s.preds[b].iter().all(|p| (*p as usize) < b || self.s.dom(b as u32, *p)));
        if plain { self.tree(0, &mut vec![]); self.b(&[0x00, 0x0B]) } else { self.table() }
        // the first locals are the parameters; the last two are for short work
        let f = self.f; let mut head = vec![]; let mut runs: Vec<(u32, u8)> = vec![]; for v in f.params..f.regs { let t = if self.float[v as usize] { F64 } else { I64 }; match runs.last_mut() { Some(r) if r.1 == t => r.0 += 1, _ => runs.push((1, t)) } } runs.push((2, I64)); runs.push((1, I32));
        leb(&mut head, runs.len() as u64); for (n, t) in runs { leb(&mut head, n as u64); head.push(t) } head.extend(self.o); head
    }
    /// Blocks by the tree of who must be passed before whom (N. Ramsey, "Beyond Relooper"): what several ways lead to
    /// stands behind a block that those ways leave.
    fn tree(&mut self, b: u32, around: &mut Vec<To>) {
        let head = self.head[b as usize]; if head { self.b(&[0x03, EMPTY]); around.push(To::Again(b)) }
        let mut later: Vec<u32> = self.kids[b as usize].iter().copied().filter(|k| self.join[*k as usize]).collect(); later.sort_unstable(); self.within(b, &later, around); if head { around.pop(); self.b(&[0x0B]) }
    }
    fn within(&mut self, b: u32, later: &[u32], around: &mut Vec<To>) {
        if let Some((y, rest)) = later.split_last() { // the last one is outermost
            self.b(&[0x02, EMPTY]); around.push(To::After(*y)); self.within(b, rest, around); around.pop(); self.b(&[0x0B]); return self.tree(*y, around)
        }
        let c = &self.f.blocks[b as usize]; for i in &c[..c.len() - 1] { self.one(i) }
        match c.last().unwrap() {
            I::Jmp(t) => self.go(b, *t, around), I::Br(x, y, n) => { self.g(*x); self.b(&[0x50, 0x45, 0x04, EMPTY]); around.push(To::Other); self.go(b, *y, around); self.b(&[0x05]); self.go(b, *n, around); around.pop(); self.b(&[0x0B]) }
            I::Switch(x, lo, to, no) => {
                // targets that only this block leads to stand behind blocks of their own
                let mut own: Vec<u32> = to.iter().chain([no]).copied().filter(|t| !self.join[*t as usize] && !self.head[*t as usize] && self.idom[*t as usize] == b).collect(); own.sort_unstable(); own.dedup(); for t in own.iter().rev() { self.b(&[0x02, EMPTY]); around.push(To::After(*t)) }
                let far = |t: u32| around.iter().rev().position(|x| *x == To::After(t) || *x == To::Again(t)).expect("a place to go") as u64;
                self.g(*x); self.i64(*lo); self.b(&[0x7D]); let l = self.extra; self.raw_set(l); self.raw_get(l); self.i64(to.len() as i64); self.b(&[0x5A, 0x0D]); let d = far(*no); leb(&mut self.o, d); self.raw_get(l); self.b(&[0xA7, 0x0E]); leb(&mut self.o, to.len() as u64); for t in to { let d = far(*t); leb(&mut self.o, d) } let d = far(*no); leb(&mut self.o, d);
                for t in own { around.pop(); self.b(&[0x0B]); self.tree(t, around) }
            }
            i => self.one(i),
        }
    }
    fn go(&mut self, from: u32, t: u32, around: &mut Vec<To>) {
        if self.s.dom(t, from) && self.head[t as usize] { let d = around.iter().rev().position(|x| *x == To::Again(t)).unwrap(); self.o.push(0x0C); leb(&mut self.o, d as u64) }
        else if self.join[t as usize] { let d = around.iter().rev().position(|x| *x == To::After(t)).unwrap(); self.o.push(0x0C); leb(&mut self.o, d as u64) } else { self.tree(t, around) }
    }
    /// Any shape at all: a loop around a table of blocks. Slower, and hardly ever needed.
    fn table(&mut self) {
        let n = self.f.blocks.len() as u32; let l = self.extra + 1; self.b(&[0x03, EMPTY]); for _ in 0..n { self.b(&[0x02, EMPTY]) } self.raw_get(l); self.b(&[0xA7, 0x0E]); leb(&mut self.o, n as u64 - 1); for b in 0..n { leb(&mut self.o, b as u64) }
        for b in 0..n { self.b(&[0x0B]); let c = &self.f.blocks[b as usize]; for i in &c[..c.len() - 1] { self.one(i) } let up = (n - 1 - b) as u64;
            match c.last().unwrap() { I::Jmp(t) => { self.i64(*t as i64); self.raw_set(l); self.o.push(0x0C); leb(&mut self.o, up) } I::Br(x, y, z) => { self.i64(*y as i64); self.i64(*z as i64); self.g(*x); self.b(&[0x50, 0x45, 0x1B]); self.raw_set(l); self.o.push(0x0C); leb(&mut self.o, up) }
                I::Switch(x, lo, to, no) => { self.i64(*no as i64); self.raw_set(l); for (k, t) in to.iter().enumerate() { self.g(*x); self.i64(lo + k as i64); self.b(&[0x51, 0x04, EMPTY]); self.i64(*t as i64); self.raw_set(l); self.b(&[0x0B]) } self.o.push(0x0C); leb(&mut self.o, up) } i => self.one(i) } }
        self.b(&[0x0B, 0x00, 0x0B])
    }
    /// The number in `extra` must be of kind `k`; the rest of its bits says whether it is.
    fn fit(&mut self, k: IK, why: i32, x: Option<V>, code: i32, s: Site) { let l = self.extra; let (lo, hi) = k.range(); if k.signed() { self.raw_get(l); self.i64(lo as i64); self.b(&[0x7D]); self.i64((hi - lo) as i64); self.b(&[0x56]) } else { self.raw_get(l); self.i64(hi as i64); self.b(&[0x56]) } self.stop(why, x, None, code, s) }
    fn wide(&mut self, k: IK) { match k { IK::I8 => self.b(&[0xC2]), IK::I16 => self.b(&[0xC3]), IK::I32 => self.b(&[0xC4]), IK::U8 => { self.i64(255); self.b(&[0x83]) } IK::U16 => { self.i64(65535); self.b(&[0x83]) } IK::U32 => { self.i64(0xFFFF_FFFF); self.b(&[0x83]) } _ => {} } }
    fn place(&mut self, p: V, i: V, e: u8) { self.p(p); self.g(i); self.b(&[0xA7]); match width(e) { 1 => {} w => { self.i32(w.trailing_zeros() as i32); self.b(&[0x74]) } } self.b(&[0x6A]) }
    fn load(&mut self, e: u8, d: V) { match e { ek::W8 if self.float[d as usize] => { self.mem(0x2B, 3, 0); return self.raw_set(d) } ek::W8 => self.mem(0x29, 3, 0), ek::U8 => self.mem(0x31, 0, 0), ek::I8 => self.mem(0x30, 0, 0), ek::U16 => self.mem(0x33, 1, 0), ek::I16 => self.mem(0x32, 1, 0), ek::U32 => self.mem(0x35, 2, 0), _ => self.mem(0x34, 2, 0) } self.set(d) }
    fn store(&mut self, e: u8, v: V, off: u32) { if e == ek::W8 && self.float[v as usize] && self.konst[v as usize].is_none() { self.raw_get(v); return self.mem(0x39, 3, off) } self.g(v); match width(e) { 1 => self.mem(0x3C, 0, off), 2 => self.mem(0x3D, 1, off), 4 => self.mem(0x3E, 2, off), _ => self.mem(0x37, 3, off) } }
    /// Runs `f` only when the value is an object.
    fn object(&mut self, v: V, sure: bool, f: impl FnOnce(&mut Self)) { if sure { return f(self) } self.g(v); self.i64(1); self.b(&[0x83, 0x50]); self.g(v); self.b(&[0x50, 0x45, 0x71, 0x04, EMPTY]); f(self); self.b(&[0x0B]) }
    fn one(&mut self, i: &I) {
        let l = self.extra; let l32 = self.extra + 2; let kn = |k: IK| k as i32;
        match i {
            I::Const(d, v) => if self.konst[*d as usize].is_none() { if self.float[*d as usize] { self.o.push(0x44); self.o.extend(v.to_le_bytes()); self.raw_set(*d) } else { self.i64(*v); self.raw_set(*d) } },
            I::Mov(d, s) => if self.float[*d as usize] { self.x(*s); self.raw_set(*d) } else { self.g(*s); self.raw_set(*d) },
            I::Str(d, x) => { self.global(G_STRS); self.mem(0x29, 3, 8 * x); self.set(*d) }
            I::Dup(v, sure) => { if self.konst[*v as usize].is_some() { return } self.object(*v, *sure, |g| { g.p(*v); g.mem(0x28, 2, 0); g.raw_set(l32); g.raw_get(l32); g.i32(0); g.b(&[0x4A, 0x04, EMPTY]); g.p(*v); g.raw_get(l32); g.i32(1); g.b(&[0x6A]); g.mem(0x36, 2, 0); g.b(&[0x0B]) }) }
            I::Drop(v, sure) => { if self.konst[*v as usize].is_some() { return } self.object(*v, *sure, |g| { g.p(*v); g.mem(0x28, 2, 0); g.raw_set(l32); g.raw_get(l32); g.i32(1); g.b(&[0x46, 0x04, EMPTY]); g.g(*v); g.call(END); g.b(&[0x05]); g.raw_get(l32); g.i32(0); g.b(&[0x4A, 0x04, EMPTY]); g.p(*v); g.raw_get(l32); g.i32(1); g.b(&[0x6B]); g.mem(0x36, 2, 0); g.b(&[0x0B, 0x0B]) }) }
            I::Arith(Op::Rem, NK::F, d, x, y, _) => { self.g(*x); self.g(*y); self.call(REM); self.set(*d) }
            I::Arith(op, NK::F, d, x, y, _) => { self.x(*x); self.x(*y); self.b(&[match op { Op::Add => 0xA0, Op::Sub => 0xA1, Op::Mul => 0xA2, _ => 0xA3 }]); self.setx(*d) }
            I::Arith(op, NK::I(k), d, x, y, s) => match op {
                Op::Div | Op::Rem => {
                    let c = self.konst[*y as usize]; if c.is_none_or(|c| c == 0) { self.g(*y); self.b(&[0x50]); self.stop(T_ZERO, None, None, kn(*k), *s) }
                    if k.signed() && c.is_none_or(|c| c == -1) { let least = k.range().0 as i64; if *op == Op::Div { self.g(*x); self.i64(least); self.b(&[0x51]); self.g(*y); self.i64(-1); self.b(&[0x51, 0x71]); self.stop(T_OVER, None, None, kn(*k), *s) } }
                    self.g(*x); self.g(*y); self.b(&[match (*op == Op::Div, *k == IK::U64) { (true, false) => 0x7F, (true, true) => 0x80, (false, false) => 0x81, (false, true) => 0x82 }]); self.set(*d)
                }
                Op::Mul if matches!(k, IK::I64 | IK::U64) => {
                    // short numbers cannot run over; the runtime looks at the others
                    self.g(*x); self.i64(1 << 31); self.b(&[0x7C]); self.g(*y); self.i64(1 << 31); self.b(&[0x7C, 0x84]); self.i64(32); self.b(&[0x88, 0x50]); if *k == IK::U64 { self.g(*x); self.g(*y); self.b(&[0x84]); self.i64(0); self.b(&[0x59, 0x71]) }
                    self.b(&[0x04, EMPTY]); self.g(*x); self.g(*y); self.b(&[0x7E]); self.raw_set(l); self.b(&[0x05]); self.i32(kn(*k)); self.g(*x); self.g(*y); self.i32(*s as i32); self.call(MUL); self.raw_set(l); self.check(); self.b(&[0x0B]); self.raw_get(l); self.set(*d)
                }
                op => {
                    self.g(*x); self.g(*y); self.b(&[match op { Op::Add => 0x7C, Op::Sub => 0x7D, _ => 0x7E }]); self.raw_set(l);
                    match (k, op) {
                        (IK::I64, op) => { self.g(*x); self.raw_get(l); self.b(&[0x85]); if *op == Op::Add { self.g(*y); self.raw_get(l) } else { self.g(*x); self.g(*y) } self.b(&[0x85, 0x83]); self.i64(0); self.b(&[0x53]); self.stop(T_OVER, None, None, kn(*k), *s) }
                        (IK::U64, Op::Add) => { self.raw_get(l); self.g(*x); self.b(&[0x54]); self.stop(T_OVER, None, None, kn(*k), *s) } (IK::U64, _) => { self.g(*x); self.g(*y); self.b(&[0x54]); self.stop(T_OVER, None, None, kn(*k), *s) }
                        (k, _) => self.fit(*k, T_OVER, None, kn(*k), *s),
                    } self.raw_get(l); self.set(*d)
                }
            },
            I::Cmp(op, NK::F, d, x, y) => { self.x(*x); self.x(*y); self.b(&[match op { Op::Eq => 0x61, Op::Ne => 0x62, Op::Lt => 0x63, Op::Gt => 0x64, Op::Le => 0x65, _ => 0x66 }, 0xAD]); self.set(*d) }
            I::Cmp(op, NK::I(k), d, x, y) => { self.g(*x); self.g(*y); let u = *k == IK::U64; self.b(&[match (op, u) { (Op::Eq, _) => 0x51, (Op::Ne, _) => 0x52, (Op::Lt, false) => 0x53, (Op::Lt, _) => 0x54, (Op::Gt, false) => 0x55, (Op::Gt, _) => 0x56, (Op::Le, false) => 0x57, (Op::Le, _) => 0x58, (_, false) => 0x59, _ => 0x5A }, 0xAD]); self.set(*d) }
            I::Neg(NK::F, d, x, _) => { self.x(*x); self.b(&[0x9A]); self.setx(*d) } I::Neg(NK::I(k), d, x, s) => { self.g(*x); if k.signed() { self.i64(k.range().0 as i64); self.b(&[0x51]) } else { self.b(&[0x50, 0x45]) } self.stop(T_OVER, None, None, kn(*k), *s); self.i64(0); self.g(*x); self.b(&[0x7D]); self.set(*d) }
            I::Not(d, x) => { self.g(*x); self.b(&[0x50, 0xAD]); self.set(*d) }
            I::Conv(a, t, d, x, s) => match (a, t) {
                (NK::F, NK::F) => { self.x(*x); self.setx(*d) } (NK::I(k), NK::F) => { self.g(*x); self.b(&[if *k == IK::U64 { 0xBA } else { 0xB9 }]); self.setx(*d) }
                (NK::F, NK::I(t)) => { self.i32(kn(*t)); self.g(*x); self.i32(*s as i32); self.call(F2I); self.set(*d); self.check() }
                (NK::I(a), NK::I(t)) => { let code = kn(*a) << 8 | kn(*t); let (r0, r1) = (a.range(), t.range()); if r0.0 < r1.0 || r0.1 > r1.1 { if *t == IK::U64 || *a == IK::U64 && *t == IK::I64 { self.g(*x); self.i64(0); self.b(&[0x53]); self.stop(T_CONV, Some(*x), None, code, *s) } else if *a == IK::U64 { self.g(*x); self.i64(r1.1 as i64); self.b(&[0x56]); self.stop(T_CONV, Some(*x), None, code, *s) } else { self.g(*x); self.raw_set(l); self.fit(*t, T_CONV, Some(*x), code, *s) } } self.g(*x); self.set(*d) }
            },
            I::Bits(o, k, d, x, y) => {
                let n = k.bits() as i64; self.g(*x); match o { BO::Shl | BO::Shr => { self.g(*y); self.i64(n - 1); self.b(&[0x83]); self.b(&[if *o == BO::Shl { 0x86 } else if k.signed() { 0x87 } else { 0x88 }]) } o => { self.g(*y); self.b(&[match o { BO::And => 0x83, BO::Or => 0x84, BO::Xor => 0x85, BO::Sub => 0x7D, BO::Mul => 0x7E, _ => 0x7C }]) } }
                if !matches!(o, BO::And | BO::Or | BO::Xor | BO::Shr) { self.wide(*k) } self.set(*d)
            }
            I::Float(o, d, x) => { self.x(*x); self.b(&[match o { FO::Sqrt => 0x9F, FO::Floor => 0x9C, FO::Ceil => 0x9B }]); self.setx(*d) }
            I::Call(d, f, a) => { for v in a { self.g(*v) } let f = self.at[*f as usize]; self.call(f); self.set(*d); self.check() }
            I::CallV(d, f, a) => { self.g(*f); for v in a { self.g(*v) } self.p(*f); self.mem(0x28, 2, O_TAG as u32); self.o.push(0x11); leb(&mut self.o, a.len() as u64 + 1); self.o.push(0); self.set(*d); self.check() }
            I::Rt(d, f, a, s) => { self.args(a); self.i32(*f as i32); self.i32(a.len() as i32); self.i32(*s as i32); self.call(RT); self.set(*d); self.check() }
            I::New(d, t, m, a) => { self.args(a); self.i32(*t as i32); self.i64(*m as i64); self.i32(a.len() as i32); self.call(NEW); self.set(*d) }
            I::Get(d, x, i) => { self.p(*x); let off = (O_FIELDS + 8 * *i as usize) as u32; if self.float[*d as usize] { self.mem(0x2B, 3, off); self.raw_set(*d) } else { self.mem(0x29, 3, off); self.raw_set(*d) } } I::Put(x, i, v) => { self.p(*x); self.store(ek::W8, *v, (O_FIELDS + 8 * *i as usize) as u32) }
            I::Tag(d, x) => { self.g(*x); self.i64(1); self.b(&[0x83, 0x50, 0x04, I64]); self.p(*x); self.mem(0x35, 2, O_TAG as u32); self.b(&[0x05]); self.g(*x); self.i64(1); self.b(&[0x88, 0x0B]); self.set(*d) }
            I::Uniq(d, x, sure) => { self.g(*x); self.raw_set(l); self.object(*x, *sure, |g| { g.p(*x); g.mem(0x28, 2, 0); g.i32(1); g.b(&[0x47, 0x04, EMPTY]); g.g(*x); g.call(UNIQ); g.raw_set(l); g.b(&[0x0B]) }); self.raw_get(l); self.set(*d) }
            I::Len(d, x) => { self.p(*x); self.mem(0x29, 3, O_LEN as u32); self.set(*d) } I::Ptr(d, x) => { self.p(*x); self.mem(0x35, 2, O_PTR as u32); self.set(*d) }
            I::Chk(x, n, s) => { self.g(*x); self.g(*n); self.b(&[0x5A]); self.stop(T_RANGE, Some(*x), Some(*n), 0, *s) }
            I::Ld(d, p, i, e) => { self.place(*p, *i, *e); self.load(*e, *d) } I::St(p, i, v, e) => { self.place(*p, *i, *e); self.store(*e, *v, 0) }
            I::Push(x, v, e) => {
                self.p(*x); self.mem(0x29, 3, O_LEN as u32); self.raw_set(l); self.raw_get(l); self.p(*x); self.mem(0x29, 3, O_CAP as u32); self.b(&[0x54, 0x04, EMPTY]);
                self.p(*x); self.mem(0x28, 2, O_PTR as u32); self.raw_get(l); self.b(&[0xA7]); let w = width(*e); if w > 1 { self.i32(w.trailing_zeros() as i32); self.b(&[0x74]) } self.b(&[0x6A]); self.store(*e, *v, 0); self.p(*x); self.raw_get(l); self.i64(1); self.b(&[0x7C]); self.mem(0x37, 3, O_LEN as u32);
                self.b(&[0x05]); self.g(*x); self.g(*v); self.call(PUSH); self.b(&[0x0B])
            }
            I::Get2(..) | I::Put2(..) | I::Arith2(..) | I::Both(..) | I::Sum2(..) | I::Half(..) | I::Join(..) | I::Sqrt2(..) | I::Load2(..) | I::Sums(..) | I::Upper2(..) => unreachable!("only the code generator makes pairs"),
            I::Cap(d, x) => { self.p(*x); self.mem(0x29, 3, O_CAP as u32); self.set(*d) } I::SetLen(x, n) => { self.p(*x); self.g(*n); self.mem(0x37, 3, O_LEN as u32) }
            I::Own(d, x, p, i, sure) => { self.one(&I::Uniq(*d, *x, *sure)); self.one(&I::St(*p, *i, *d, ek::W8)) }
            I::Pack(p) => { self.g(p.from); self.set(p.d) }
            I::Out(i, v) => { self.global(G_CTX); self.store(ek::W8, *v, OUT + 8 * i) } I::In(d, i) => { self.global(G_CTX); self.mem(0x29, 3, OUT + 8 * i); self.set(*d) }
            I::Poll => {} I::Ret(v) => { self.g(*v); self.b(&[0x0F]) } I::Jmp(_) | I::Br(..) | I::Switch(..) => unreachable!("written by the caller"), I::At(..) | I::AtPut(..) => unreachable!("taken apart by the optimizer"),
        }
    }
}
/// The names of the built-in functions that a program uses.
pub fn names(used: &[u16]) -> Vec<String> { used.iter().map(|i| crate::rt::TABLE[*i as usize].0.to_string()).collect() }
