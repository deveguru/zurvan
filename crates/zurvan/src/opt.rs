//! The optimizer: register code to better register code. The reference engine runs the program as it was written, the
//! fast one runs what comes out of here, and the tests compare the two.
//!
//! Every function goes through a few rounds: put small functions in place, turn loops so that they test at the end,
//! then a form where every register is written once (SSA) for the real work, and back.
use crate::{ast::Op, ir::*, lower::INSIDE, rt::{self, IK}, vm};
use std::collections::{HashMap, HashSet};

/// Every pass can be switched off by name, `ZURVAN_WITHOUT=inline,values`, so that a wrong answer shows which one is to blame.
/// A register that no value has.
pub const NONE: u32 = u32::MAX;
pub const PASSES: &[&str] = &["inline", "thread", "values", "hoist", "scalar", "count", "pack", "alloc", "push", "uniq", "switch", "short", "less", "lists", "polls", "pairs", "unroll", "sizes"];
pub fn without(n: &str) -> bool { static W: std::sync::LazyLock<Vec<String>> = std::sync::LazyLock::new(|| std::env::var("ZURVAN_WITHOUT").unwrap_or_default().split(',').map(String::from).collect()); W.iter().any(|x| x == n || x == "all") }

type Blocks = Vec<Vec<I>>;
const NO: u32 = u32::MAX;

// ---- the shape of a function
pub struct Loop { pub head: u32, pub body: Vec<bool>, pub latch: Vec<u32> }
/// Predecessors, dominators and loops. The blocks must be in the order that `tidy` gives them.
pub struct Shape { pub preds: Vec<Vec<u32>>, idom: Vec<u32>, span: Vec<(u32, u32)>, pub depth: Vec<u32>, pub loops: Vec<Loop> }
fn next(b: &[I]) -> Vec<u32> { b.last().map_or(vec![], |i| i.next()) }
impl Shape {
    pub fn new(b: &[Vec<I>]) -> Shape {
        let n = b.len(); let mut preds = vec![vec![]; n]; for (i, c) in b.iter().enumerate() { for t in next(c) { preds[t as usize].push(i as u32) } }
        let mut idom = vec![NO; n]; idom[0] = 0; let mut again = true;
        while again { again = false; for i in 1..n { let mut d = NO; for &p in &preds[i] { if idom[p as usize] == NO { continue } if d == NO { d = p } else { let (mut x, mut y) = (p, d); while x != y { while x > y { x = idom[x as usize] } while y > x { y = idom[y as usize] } } d = x } } if d != idom[i] { idom[i] = d; again = true } } }
        let mut kids = vec![vec![]; n]; for i in 1..n { if idom[i] != NO { kids[idom[i] as usize].push(i as u32) } }
        let mut span = vec![(0, 0); n]; let mut t = 0; let mut st = vec![(0u32, false)]; while let Some((x, done)) = st.pop() { t += 1; if done { span[x as usize].1 = t } else { span[x as usize].0 = t; st.push((x, true)); for k in &kids[x as usize] { st.push((*k, false)) } } }
        let mut s = Shape { preds, idom, span, depth: vec![0; n], loops: vec![] };
        for h in 0..n as u32 {
            let latch: Vec<u32> = s.preds[h as usize].iter().copied().filter(|p| s.dom(h, *p)).collect(); if latch.is_empty() { continue }
            let mut body = vec![false; n]; body[h as usize] = true; let mut st = latch.clone(); while let Some(x) = st.pop() { if !std::mem::replace(&mut body[x as usize], true) { st.extend(&s.preds[x as usize]) } }
            for i in 0..n { s.depth[i] += body[i] as u32 } s.loops.push(Loop { head: h, body, latch })
        }
        s
    }
    /// The last block that every way to a block passes.
    pub fn idom(&self) -> &[u32] { &self.idom }
    /// Whether every way to `b` passes `a`.
    pub fn dom(&self, a: u32, b: u32) -> bool { let (x, y) = (self.span[a as usize], self.span[b as usize]); x.0 <= y.0 && y.1 <= x.1 }
}
/// Which registers are still needed at the start of every block.
pub fn live_in(b: &[Vec<I>], regs: u32) -> Vec<Vec<u64>> {
    let w = (regs as usize).div_ceil(64); let mut gen_ = vec![vec![0u64; w]; b.len()]; let mut kill = gen_.clone();
    for (i, c) in b.iter().enumerate() { for x in c { x.uses(|u| if kill[i][u as usize / 64] >> (u % 64) & 1 == 0 { gen_[i][u as usize / 64] |= 1 << (u % 64) }); if let Some(d) = x.def() { kill[i][d as usize / 64] |= 1 << (d % 64) } } }
    let mut live = gen_.clone(); let mut again = true;
    while again { again = false; for i in (0..b.len()).rev() { for t in next(&b[i]) { for k in 0..w { let v = live[i][k] | live[t as usize][k] & !kill[i][k]; if v != live[i][k] { live[i][k] = v; again = true } } } } }
    live
}
/// Removes what cannot be reached, joins blocks that follow each other, and numbers the blocks so that everything comes after what leads to it.
pub fn tidy(b: &mut Blocks) {
    for c in b.iter_mut() { if let Some(i) = c.iter().position(|i| i.ends()) { c.truncate(i + 1) } if let Some(I::Br(_, y, n)) = c.last() { if y == n { let y = *y; c.pop(); c.push(I::Jmp(y)) } } }
    // a block that only goes on is left out
    let to: Vec<u32> = (0..b.len()).map(|i| { let mut t = i; for _ in 0..b.len() { match b[t][..] { [I::Jmp(n)] => t = n as usize, _ => break } } t as u32 }).collect();
    for c in b.iter_mut() { if let Some(l) = c.last_mut() { l.retarget(|t| *t = to[*t as usize]) } if let Some(I::Br(_, y, n)) = c.last() { if y == n { let y = *y; c.pop(); c.push(I::Jmp(y)) } } }
    let mut ways = vec![0u32; b.len()]; ways[0] = 1; let mut seen = vec![false; b.len()]; let mut st = vec![0]; while let Some(x) = st.pop() { if std::mem::replace(&mut seen[x as usize], true) { continue } for t in next(&b[x as usize]) { ways[t as usize] += 1; st.push(t) } }
    for i in 0..b.len() { if !seen[i] { continue } while let Some(&I::Jmp(t)) = b[i].last() { if ways[t as usize] != 1 || t as usize == i { break } b[i].pop(); let more = std::mem::take(&mut b[t as usize]); seen[t as usize] = false; b[i].extend(more) } }
    let mut order = vec![]; let mut state = vec![0u8; b.len()]; let mut st = vec![(0u32, false)];
    while let Some((x, done)) = st.pop() { if done { order.push(x); continue } if std::mem::replace(&mut state[x as usize], 1) != 0 { continue } st.push((x, true)); for t in next(&b[x as usize]) { if state[t as usize] == 0 { st.push((t, false)) } } }
    order.reverse(); let mut new = vec![NO; b.len()]; for (i, x) in order.iter().enumerate() { new[*x as usize] = i as u32 }
    *b = order.iter().map(|x| { let mut c = std::mem::take(&mut b[*x as usize]); if let Some(l) = c.last_mut() { l.retarget(|t| *t = new[*t as usize]) } c }).collect();
}

// ---- whole programs
/// What the passes know about the rest of the program.
struct World { elem: Vec<u8>, is_ref: Vec<bool>, get: u16, fill: u16, list: u16, filled: u16, /** change a list, but not its length */ stays: [u16; 3], map: [u16; 3], /** `%concat` and `%map_add_join` */ join: [u16; 2], changes: Vec<bool>, keeps: Vec<bool>, calm: Vec<bool>, reads: Vec<bool>, fresh: Vec<bool>, moved: Vec<u64> }
/// Built-in functions that change an argument in place; a test compares this list with the declarations of the library.
pub const CHANGES: &[&str] = &["str.push", "List.push", "List.pop", "List.insert", "List.remove", "List.clear", "List.sort", "List.append", "List.reserve", "List.reverse", "Map.remove", "%map_set", "%map_raw", "%fill", "%map_add", "%map_add_join"];
/// Built-in functions that keep an argument, so that it may have another owner afterwards.
const KEEPS: &[&str] = &["%map_add", "%list", "%map", "%map_set", "%map_raw", "%provide", "%back", "List.insert", "List.filled"];
/// Built-in functions that only calculate: they never give a value another owner.
const CALM: &[&str] = &["%frem", "%eq", "%cmp", "%concat", "print", "str.len", "str.bytes", "f64.sin", "f64.cos", "f64.tan", "f64.exp", "f64.ln", "f64.pow", "f64.round", "f64.is_nan", "f64.atan2", "f64.log10", "f64.fixed", "abs", "div_ceil", "shift_left", "shift_right", "str.push", "str.contains", "str.starts_with", "str.ends_with", "Map.has", "Map.get_or_", "Map.len", "panic", "%assert"];
/// Built-in functions that only look at their arguments, but may give what is inside them another owner.
const READS: &[&str] = &["%map_at", "Map.get", "Map.keys", "Map.values", "List.get", "List.slice", "List.concat", "List.contains", "List.len", "str.slice", "str.chars", "str.split", "str.join", "str.find", "str.code", "str.trim", "Json.encode"];
/// Their result has one owner.
const FRESH: &[&str] = &["%list", "%map", "%concat", "List.concat", "List.slice", "List.filled", "Map.keys", "Map.values"];

pub fn optimize(p: &mut IProg) {
    let set = |l: &[&str]| rt::TABLE.iter().map(|x| l.contains(&x.0)).collect();
    let w = World { elem: p.types.iter().map(|t| t.elem()).collect(), is_ref: p.types.iter().map(|t| t.is_ref()).collect(), get: rt::id("List.get"), fill: rt::id("%fill"), list: rt::id("%list"), filled: rt::id("List.filled"), stays: [rt::id("List.reserve"), rt::id("List.reverse"), rt::id("List.sort")], map: [rt::id("Map.get_or_"), rt::id("%map_set"), rt::id("%map_add")], join: [rt::id("%concat"), rt::id("%map_add_join")], changes: set(CHANGES), keeps: set(KEEPS), calm: set(CALM), reads: set(READS), fresh: set(FRESH), moved: p.fns.iter().map(|f| f.moved).collect() };
    // functions that are called come before those that call them
    let n = p.fns.len(); let mut called = vec![0u32; n]; for i in p.fns.iter().flat_map(|f| &f.blocks).flatten() { if let I::Call(_, f, _) = i { called[*f as usize] += 1 } else if let I::New(_, t, _, _) = i { if p.fns.get(*t as usize).is_some_and(|f| f.closure) { called[*t as usize] += 1 } } }
    let mut order = vec![]; let mut state = vec![false; n]; let mut st: Vec<(u32, bool)> = vec![];
    for f in 0..n as u32 { st.push((f, false)); while let Some((x, done)) = st.pop() { if done { order.push(x); continue } if std::mem::replace(&mut state[x as usize], true) { continue } st.push((x, true)); for i in p.fns[x as usize].blocks.iter().flatten() { match i { I::Call(_, f, _) => st.push((*f, false)), I::New(_, t, _, _) if p.fns.get(*t as usize).is_some_and(|f| f.closure) => st.push((*t, false)), _ => {} } } } }
    let mut done = vec![false; n];
    for id in order { let mut f = std::mem::take(&mut p.fns[id as usize]); function(&mut f, id, p, &done, &called, &w); p.fns[id as usize] = f; done[id as usize] = true }
    // the last touches, when nothing is put into another function any more
    for f in &mut p.fns { if f.blocks.is_empty() { continue } if !without("uniq") { own(f) } if !without("lists") { fill(f, &w); lists(f, &w); adds(f, &w); if !without("joins") { joins(f, &w) } } if !without("polls") { polls(f) } }
}
/// Functions that can still be reached; the others were put in place everywhere.
pub fn used(p: &IProg) -> Vec<bool> {
    let mut u = vec![false; p.fns.len()]; let mut st: Vec<u32> = p.tests.iter().map(|t| t.f).chain(p.main).collect();
    while let Some(x) = st.pop() { if std::mem::replace(&mut u[x as usize], true) { continue } for i in p.fns[x as usize].blocks.iter().flatten() { match i { I::Call(_, f, _) => st.push(*f), I::New(_, t, _, _) if p.fns.get(*t as usize).is_some_and(|f| f.closure) => st.push(*t), _ => {} } } } u
}
fn size(f: &IFn) -> usize { f.blocks.iter().map(|b| b.len()).sum() }
fn function(f: &mut IFn, id: u32, p: &IProg, done: &[bool], called: &[u32], w: &World) {
    if f.blocks.is_empty() { return } // left out of a built program, because only its tests need it
    expand(f, w); tidy(&mut f.blocks); let mut selfish = true; let mut again = false;
    for round in 0..12 {
        let mut put = round < 7 && !without("inline") && inline(f, id, p, done, called, std::mem::take(&mut selfish)); if put { tidy(&mut f.blocks) }
        if !without("thread") { turn(f); for _ in 0..3 { if !thread(f) { break } put = true } }
        if round > 0 && round < 5 && !without("unroll") && unroll(f) { put = true }
        if without("values") { break }
        // when nothing is left to put in place, one last time with the loops in their final form
        // what was written out has branches whose answers are known: they go first, then comes the last look
        let last = round > 0 && !put && !std::mem::take(&mut again) || round == 11; Ssa::new(f, w).run(f, last); tidy(&mut f.blocks); if last { if round < 9 && !without("unroll") && unroll(f) { again = true; continue } if !without("short") { short(f) } break }
    }
}
/// Built-in things that are better as several small steps.
fn expand(f: &mut IFn, w: &World) {
    let mut regs = f.regs; let mut r = || { regs += 1; regs - 1 }; let mut i = 0;
    while i < f.blocks.len() {
        let old = std::mem::take(&mut f.blocks[i]); let mut o = vec![]; let mut at = i;
        for x in old { match x {
            I::At(d, l, k, s, e) => { if s != INSIDE { let n = r(); o.push(I::Len(n, l)); o.push(I::Chk(k, n, s)) } let q = r(); o.push(I::Ptr(q, l)); o.push(I::Ld(d, q, k, e)) }
            I::AtPut(l, k, v, e) => { let q = r(); o.push(I::Ptr(q, l)); o.push(I::St(q, k, v, e)) }
            I::Rt(d, g, a, _) if g == w.get && konst(&o, a[2]).is_some() => {
                let t = konst(&o, a[2]).unwrap() as usize; let (n, c, q, x) = (r(), r(), r(), r()); let k = f.blocks.len() as u32; let (l, i) = (a[0], a[1]);
                // one compare is enough when it is done without a sign
                o.push(I::Len(n, l)); o.push(I::Cmp(Op::Lt, NK::I(IK::U64), c, i, n)); o.push(I::Br(c, k, k + 1)); f.blocks[at] = std::mem::take(&mut o); at = k as usize + 2;
                let mut y = vec![I::Ptr(q, l), I::Ld(x, q, i, w.elem[t])]; if w.is_ref[t] { y.push(I::Dup(x, false)) } y.push(I::New(d, 1, w.is_ref[t] as u64, vec![x])); y.push(I::Jmp(k + 2)); f.blocks.push(y); f.blocks.push(vec![I::Const(d, 1), I::Jmp(k + 2)]); f.blocks.push(vec![])
            }
            x => o.push(x),
        } }
        f.blocks[at] = o; i += 1
    }
    f.regs = regs
}
fn konst(o: &[I], v: V) -> Option<i64> { o.iter().rev().find(|i| i.def() == Some(v)).and_then(|i| if let I::Const(_, k) = i { Some(*k) } else { None }) }

fn inline(f: &mut IFn, id: u32, p: &IProg, done: &[bool], called: &[u32], selfish: bool) -> bool {
    let mut depth: Vec<(u32, u32)> = Shape::new(&f.blocks).depth.into_iter().map(|d| (d, 0)).collect(); let me = if selfish && size(f) <= 30 { Some(f.clone()) } else { None }; let mut any = false; let mut i = 0; let mut all = size(f);
    while i < f.blocks.len() {
        // how deep in loops, and how often this function is already inside itself
        let (d0, own) = depth[i];
        let Some(k) = f.blocks[i].iter().position(|x| if let I::Call(_, g, _) = x { let g = *g; if g == id { me.is_some() && own < 3 && all < 250 } else { let s = size(&p.fns[g as usize]); done[g as usize] && (s <= 30 || s <= 110 && d0 > 0 || s <= 500 && called[g as usize] == 1) && all + s < 2500 } } else { false }) else { i += 1; continue };
        let rest = f.blocks[i].split_off(k + 1); let Some(I::Call(d, g, a)) = f.blocks[i].pop() else { unreachable!() }; let g = if g == id { me.as_ref().unwrap() } else { &p.fns[g as usize] }; all += size(g);
        let (r, b) = (f.regs, f.blocks.len() as u32); let after = b + g.blocks.len() as u32; f.regs += g.regs + 8; let outs = r + g.regs;
        for (i2, x) in a.into_iter().enumerate() { f.blocks[i].push(I::Mov(r + i2 as V, x)) } f.blocks[i].push(I::Jmp(b));
        for c in &g.blocks { depth.push((d0, own + 1)); f.blocks.push(c.iter().flat_map(|x| { let mut x = x.clone(); x.change(|u| *u += r, |d| *d += r); x.retarget(|t| *t += b); match x { I::Ret(v) => vec![I::Mov(d, v), I::Jmp(after)], I::Out(i, v) => vec![I::Mov(outs + i, v)], x => vec![x] } }).collect()) }
        // what comes back for `mut` parameters
        let mut head = true; depth.push((d0, own)); f.blocks.push(rest.into_iter().map(|x| match x { I::In(d, i) if head => I::Mov(d, outs + i), x => { head = false; x } }).collect()); any = true;
        // the rest of this block is looked at later, as a new block
    }
    any
}

/// Loops test at their end: the test at the top is copied to every place that leads to it.
fn turn(f: &mut IFn) {
    for _ in 0..40 {
        let s = Shape::new(&f.blocks); let mut hit = false;
        for l in &s.loops {
            let h = l.head as usize; let c = &f.blocks[h]; let Some(I::Br(_, y, n)) = c.last() else { continue };
            let stay = if l.body[*y as usize] { *y } else { *n } as usize; if matches!(f.blocks[stay].last(), Some(I::Jmp(t)) if *t == l.head) && f.blocks[stay].iter().all(|i| matches!(i, I::Mov(..) | I::Jmp(_))) { continue } // it tests at the end already
            if c.len() > 14 || l.body[*y as usize] == l.body[*n as usize] || s.preds[h].len() > 5 || l.latch.iter().any(|x| *x == l.head || !matches!(f.blocks[*x as usize].last(), Some(I::Jmp(_)))) { continue }
            if s.preds[h].iter().any(|p| !matches!(f.blocks[*p as usize].last(), Some(I::Jmp(_)))) { continue }
            let c = c.clone(); for p in &s.preds[h] { f.blocks[*p as usize].pop(); f.blocks[*p as usize].extend(c.iter().cloned()) } hit = true; break
        }
        if !hit { return } tidy(&mut f.blocks)
    }
}
/// `a || b` first becomes a number and is then asked again. A block that only asks is put at the end of every way to it, and
/// where the answer is known there, or was just calculated, the number is never made.
fn short(f: &mut IFn) {
    for _ in 0..4 {
        let n = f.blocks.len(); let mut into = vec![0u32; n]; let mut uses: HashMap<V, u32> = HashMap::new(); let mut sets: HashMap<V, u32> = HashMap::new(); let mut konst: HashMap<V, i64> = HashMap::new();
        for b in &mut f.blocks { for t in next(b) { into[t as usize] += 1 } for i in b { if let Some(d) = i.def() { *sets.entry(d).or_default() += 1; if let I::Const(_, k) = i { konst.insert(d, *k); } } i.change(|u| *uses.entry(*u).or_default() += 1, |_| {}) } } konst.retain(|v, _| sets[v] == 1);
        let mut any = false;
        for t in 1..n { let [I::Br(c, y, z)] = f.blocks[t][..] else { continue }; if y == z || y as usize == t || z as usize == t { continue }
            // the number is only for this question: then what it was made from can be asked instead
            let mine = uses.get(&c) == Some(&1); let from: Vec<usize> = (0..n).filter(|p| *p != t && matches!(f.blocks[*p].last(), Some(I::Jmp(x)) if *x as usize == t)).collect(); if from.is_empty() || from.len() > 6 { continue }
            for p in from { let b = &mut f.blocks[p]; b.pop(); let last = b.last().cloned(); match last {
                Some(I::Mov(d, x)) if d == c && konst.contains_key(&x) => { if mine { b.pop(); } b.push(I::Jmp(if konst[&x] != 0 { y } else { z })) }
                Some(I::Mov(d, x)) if d == c && mine => { b.pop(); b.push(I::Br(x, y, z)) }
                _ => b.push(I::Br(c, y, z)) } any = true } }
        if !any { break } tidy(&mut f.blocks)
    }
}
/// An element that is made unshared and put back: most of the time it is the same object, so nothing has to be written.
fn own(f: &mut IFn) {
    for c in &mut f.blocks { let mut k = 0; while k + 1 < c.len() {
        if let (I::Uniq(d, x, s), I::St(p, i, v, 0)) = (&c[k], &c[k + 1]) { if d == v && d != p && d != i {
            let same = c[..k].iter().rev().take_while(|j| !matches!(j, I::St(..) | I::Own(..) | I::Rt(..) | I::Call(..) | I::CallV(..) | I::Push(..) | I::Poll | I::Pack(_)) && j.def() != Some(*p) && j.def() != Some(*i)).find(|j| j.def() == Some(*x)).is_some_and(|j| matches!(j, I::Ld(_, q, n, 0) if q == p && n == i));
            if same { let o = I::Own(*d, *x, *p, *i, *s); c[k] = o; c.remove(k + 1); } } } k += 1 } }
}
/// A loop that only adds the same number to a list does all turns but the last one at once.
fn fill(f: &mut IFn, w: &World) {
    let s = Shape::new(&f.blocks); let konst = numbers(f);
    for l in &s.loops {
        let h = l.head as usize; let (mut push, mut step, mut on) = (None, None, None); let [t] = l.latch[..] else { continue }; let t = t as usize; if l.body.iter().filter(|b| **b).count() != 1 + (t != h) as usize { continue }
        let I::Br(c, y, _) = *f.blocks[h].last().unwrap() else { continue }; let mut good = true;
        for i in &f.blocks[h] { match i { I::Poll => {} I::Bits(BO::Step, IK::I64, d, i, o) if konst.get(o) == Some(&1) && step.is_none() => step = Some((*d, *i)), I::Push(l, v, _) if push.is_none() => push = Some((*l, *v)), I::Cmp(Op::Lt, NK::I(IK::I64), d, a, n) if *d == c && step.is_some_and(|s| s.0 == *a) => on = Some(*n), I::Br(..) => {} _ => good = false } }
        let (Some((l, v)), Some((d, i)), Some(n)) = (push, step, on) else { continue }; if !good || y as usize != t || t == h || [l, v, n].iter().any(|x| *x == d || *x == i) || !matches!(f.blocks[t][..], [I::Mov(a, b), I::Jmp(_)] if a == i && b == d) { continue }
        for p in s.preds[h].iter().filter(|p| **p as usize != t) { let c = &mut f.blocks[*p as usize]; if !matches!(c.last(), Some(I::Jmp(_))) { continue } let at = c.len() - 1; c.insert(at, I::Rt(i, w.fill, vec![l, v, i, n], 0)) }
    }
}
/// An inner loop that goes through a list, one place after the other and without calling anything, ends soon by itself. The
/// loops around it still look whether somebody wants the task to stop.
fn polls(f: &mut IFn) {
    let s = Shape::new(&f.blocks); let konst = numbers(f); let mut lens: HashMap<V, bool> = HashMap::new(); for i in f.blocks.iter().flatten() { if let Some(d) = i.def() { let l = matches!(i, I::Len(..)) || konst.get(&d).is_some_and(|k| *k <= 1 << 24); lens.entry(d).and_modify(|x| *x &= l).or_insert(l); } }
    for l in &s.loops {
        let inside: Vec<usize> = (0..f.blocks.len()).filter(|b| l.body[*b]).collect(); if s.loops.iter().any(|m| m.head != l.head && l.body[m.head as usize]) || inside.iter().flat_map(|b| &f.blocks[*b]).any(|i| matches!(i, I::Call(..) | I::CallV(..) | I::Rt(..))) { continue }
        let sets = |v: V| -> Vec<&I> { inside.iter().flat_map(|b| &f.blocks[*b]).filter(|i| i.def() == Some(v)).collect() };
        // one more in every turn, and never anything else
        let next_of = |v: V, i: V| matches!(sets(v)[..], [I::Bits(BO::Step, IK::I64, _, a, o)] if *a == i && konst.get(o) == Some(&1)); let counter = |i: V| { let d = sets(i); !d.is_empty() && d.iter().all(|m| matches!(m, I::Mov(_, x) if next_of(*x, i))) };
        let good = inside.iter().filter(|b| l.latch.iter().all(|t| s.dom(**b as u32, *t))).any(|b| { let c = &f.blocks[*b]; c.iter().any(|i| match i {
            I::Chk(i, n, _) => counter(*i) && sets(*n).is_empty(),
            I::Cmp(Op::Lt, NK::I(IK::I64), d, a, n) => sets(*n).is_empty() && lens.get(n) == Some(&true) && matches!(c.last(), Some(I::Br(c, y, z)) if c == d && l.body[*y as usize] && !l.body[*z as usize]) && (counter(*a) || matches!(sets(*a)[..], [I::Bits(BO::Step, _, _, i, _)] if counter(*i))),
            _ => false }) });
        if good { for b in inside { f.blocks[b].retain(|i| !matches!(i, I::Poll)) } }
    }
}
/// `m[k] = (m.get(k) ?? 0) + x`, the way everybody counts words, looks for the key once and not twice.
fn adds(f: &mut IFn, w: &World) {
    let [get, set, add] = w.map; if !f.blocks.iter().flatten().any(|i| matches!(i, I::Rt(_, g, ..) if *g == get)) { return } let (mut uses, mut sets) = (HashMap::new(), HashMap::new()); for i in f.blocks.iter().flatten() { i.uses(|u| *uses.entry(u).or_insert(0) += 1); if let Some(d) = i.def() { *sets.entry(d).or_insert(0) += 1 } } let once = |v: &V| uses.get(v) == Some(&1) && sets.get(v) == Some(&1);
    for c in &mut f.blocks { let mut i = 0; while i + 2 < c.len() {
        if let (I::Rt(v, g, a, _), I::Arith(Op::Add, NK::I(IK::I64), n, x, y, s)) = (&c[i], &c[i + 1]) { if *g == get && once(v) && once(n) && (x == v) != (y == v) {
            let (more, m, key, d, s) = (if x == v { *y } else { *x }, a[0], a[1], a[2], *s); let mut j = i + 2; let mut own = m; while let Some(k) = c.get(j) { match k { I::Uniq(d, x, _) if *x == m => own = *d, I::Dup(..) => {} _ => break } j += 1 }
            if let Some(I::Rt(z, g, b, _)) = c.get(j) { if *g == set && b[0] == own && b[1] == key && b[2] == *n { let z = *z; c[j] = I::Rt(z, add, vec![own, key, d, more], s); c.drain(i..i + 2); } } } } i += 1 } }
}
/// `m[k] += x` with a key that is put together right before only for it: the parts go to the map, which looks the text up
/// without making it, and makes it only for a key that is new. Nothing between may change or give back a part.
fn joins(f: &mut IFn, w: &World) {
    let [concat, join] = w.join; let add = w.map[2];
    let (mut uses, mut sets): (HashMap<V, u32>, HashMap<V, u32>) = (HashMap::new(), HashMap::new()); for i in f.blocks.iter().flatten() { i.uses(|u| *uses.entry(u).or_insert(0) += 1); if let Some(d) = i.def() { *sets.entry(d).or_insert(0) += 1 } }
    for c in &mut f.blocks { let mut j = 0; while j < c.len() {
        let I::Rt(z, g, a, s) = &c[j] else { j += 1; continue }; if *g != add || a.len() != 4 || sets.get(&a[1]) != Some(&1) { j += 1; continue } let (z, s, own, key, d, more) = (*z, *s, a[0], a[1], a[2], a[3]);
        let Some(at) = c[..j].iter().rposition(|i| i.def() == Some(key)) else { j += 1; continue };
        let I::Rt(_, g2, parts, _) = &c[at] else { j += 1; continue }; if *g2 != concat { j += 1; continue } let parts = parts.clone();
        // the key may only be copied and given back besides, and only in this block
        let here: Vec<usize> = c.iter().enumerate().filter(|(_, i)| { let mut u = false; i.uses(|x| u |= x == key); u }).map(|(n, _)| n).collect();
        let fine = here.iter().all(|&n| n == j || matches!(&c[n], I::Dup(k, _) | I::Drop(k, _) if *k == key)) && here.len() as u32 == uses.get(&key).copied().unwrap_or(0) && here.iter().all(|&n| n > at);
        let vals: Vec<V> = parts.chunks(2).map(|p| p[0]).collect();
        let calm = c[at + 1..j].iter().all(|i| i.def().is_none_or(|d| !vals.contains(&d)) && !matches!(i, I::Drop(x, _) if vals.contains(x)));
        if !fine || !calm || vals.contains(&key) { j += 1; continue }
        let mut args = vec![own, d, more]; args.extend(&parts); c[j] = I::Rt(z, join, args, s);
        let mut gone: Vec<usize> = here.into_iter().filter(|&n| n != j).collect(); gone.push(at); gone.sort_unstable(); for n in gone.into_iter().rev() { c.remove(n); if n < j { j -= 1 } }
        j += 1 } }
}
/// A loop that turns a few times, and it is known how often, is written out that often. The registers stay the same ones; the
/// next look at the values then knows every counter.
fn unroll(f: &mut IFn) -> bool {
    let mut any = false; let mut tried = HashSet::new();
    'again: for _ in 0..24 {
        let s = Shape::new(&f.blocks); let konst = numbers(f); let mut all = size(f);
        for l in &s.loops {
            let h = l.head as usize; let [t] = l.latch[..] else { continue }; let t = t as usize; let body: Vec<usize> = (0..f.blocks.len()).filter(|b| l.body[*b]).collect(); let n: usize = body.iter().map(|b| f.blocks[*b].len()).sum();
            // the last block asks whether to go on, or a block after it moves the counter
            let ask = if matches!(f.blocks[t].last(), Some(I::Jmp(_))) { let [q] = s.preds[t][..] else { continue }; q as usize } else { t }; let back = if ask == t { l.head } else { t as u32 };
            let [.., I::Cmp(Op::Lt, NK::I(IK::I64), d, a, m), I::Br(c, y, out)] = f.blocks[ask][..] else { continue }; let Some(m) = konst.get(&m) else { continue }; if d != c || y != back || l.body[out as usize] || !l.body[ask] || !s.dom(ask as u32, t as u32) { continue }
            let step = |v: V, i: V| { let mut d = body.iter().flat_map(|b| &f.blocks[*b]).filter(|x| x.def() == Some(v)); matches!((d.next(), d.next()), (Some(I::Bits(BO::Step, IK::I64, _, x, o)), None) if *x == i && konst.get(o) == Some(&1)) };
            // the counter: one copy in the last block, set to a known number before the loop
            let Some(i) = f.blocks[t].iter().find_map(|x| if let I::Mov(i, b) = x { (*b == a && step(a, *i)).then_some(*i) } else { None }) else { continue }; if body.iter().flat_map(|b| &f.blocks[*b]).filter(|x| x.def() == Some(i)).count() != 1 { continue }
            let pre: Vec<u32> = s.preds[h].iter().copied().filter(|p| *p as usize != t).collect(); let [p] = pre[..] else { continue }; let mut from = None; let mut q = p; for _ in 0..6 { if let Some(x) = f.blocks[q as usize].iter().rev().find(|x| x.def() == Some(i)) { if let I::Mov(_, b) = x { from = konst.get(b).copied() } else if let I::Const(_, k) = x { from = Some(*k) } break } match s.preds[q as usize][..] { [r] => q = r, _ => break } }
            let Some(from) = from else { continue }; let turns = m.saturating_sub(from).max(1); if turns > 16 || n * turns as usize > 640 || all + n * turns as usize > 2500 || !tried.insert(l.head) { continue }
            all += n; let _ = all; let base = f.blocks.len() as u32; let k = body.len() as u32; let place: HashMap<u32, u32> = body.iter().enumerate().map(|(j, b)| (*b as u32, j as u32)).collect();
            let to = |turn: u32, x: u32| if turn == 0 { x } else { base + (turn - 1) * k + place[&x] }; let old: Vec<Vec<I>> = body.iter().map(|b| f.blocks[*b].iter().filter(|i| !matches!(i, I::Poll)).cloned().collect()).collect();
            for turn in 0..turns as u32 { for (b, c) in body.iter().zip(&old) {
                let mut c = c.clone(); let j = c.last_mut().unwrap(); if *b == ask && turn + 1 == turns as u32 { *j = I::Jmp(out) } else { j.retarget(|x| if *x as usize == h && *b == t { *x = if turn + 1 == turns as u32 { out } else { to(turn + 1, *x) } } else if l.body[*x as usize] { *x = to(turn, *x) }) }
                if turn == 0 { f.blocks[*b] = c } else { f.blocks.push(c) } } }
            any = true; tidy(&mut f.blocks); tried.clear(); continue 'again
        }
        break
    } any
}
/// Registers that hold one number all the time.
fn numbers(f: &IFn) -> HashMap<V, i64> { let mut sets: HashMap<V, u32> = (0..f.params).map(|p| (p, 1)).collect(); let mut k = HashMap::new(); for i in f.blocks.iter().flatten() { if let Some(d) = i.def() { *sets.entry(d).or_default() += 1 } if let I::Const(d, v) = i { k.insert(*d, *v); } } k.retain(|d, _| sets[d] == 1); k }
/// A loop that adds to a list keeps in registers where the list is, how many elements it has and how many fit. That is written
/// back when the loop ends, or when the list has to move. Nobody else may look at the list meanwhile.
fn lists(f: &mut IFn, w: &World) {
    let mut tried: HashSet<(u32, V)> = HashSet::new();
    'again: for _ in 0..12 {
        let s = Shape::new(&f.blocks); let mut up: Vec<V> = (0..f.regs).collect(); fn top(up: &[V], mut v: V) -> V { while up[v as usize] != v { v = up[v as usize] } v }
        // other names of the same list, and lists that something else holds too
        for i in f.blocks.iter().flatten() { if let I::Mov(d, x) | I::Uniq(d, x, _) | I::Own(d, x, ..) = i { let (a, b) = (top(&up, *d), top(&up, *x)); up[a as usize] = b } }
        let mut held = vec![false; f.regs as usize]; for i in f.blocks.iter().flatten() { let mut h = |v: &V| held[top(&up, *v) as usize] = true; match i { I::New(_, _, _, a) => a.iter().for_each(h), I::Put(_, _, v) | I::St(_, _, v, 0) | I::Push(_, v, 0) => h(v), I::Get(d, ..) | I::Ld(d, _, _, 0) => h(d), I::Rt(d, g, a, _) => { let g = *g as usize; if !w.calm[g] && !w.reads[g] { a[if w.changes[g] && !w.keeps[g] { 1 } else { 0 }..].iter().for_each(&mut h) } if !w.fresh[g] { h(d) } } I::Call(d, _, a) | I::CallV(d, _, a) => { a.iter().for_each(&mut h); h(d) } _ => {} } }
        let mut ls: Vec<&Loop> = s.loops.iter().collect(); ls.sort_by_key(|l| s.depth[l.head as usize]);
        for l in ls {
            let inside: Vec<usize> = (0..f.blocks.len()).filter(|b| l.body[*b]).collect(); let pushed: Vec<V> = { let mut v: Vec<V> = inside.iter().flat_map(|b| &f.blocks[*b]).filter_map(|i| if let I::Push(l, ..) = i { Some(*l) } else { None }).collect(); v.sort_unstable(); v.dedup(); v };
            if f.blocks.len() > 400 || pushed.len() > 3 { continue }
            for x in pushed {
                if !tried.insert((l.head, x)) { continue } let me = top(&up, x); let body = || inside.iter().flat_map(|b| &f.blocks[*b]);
                let open = held[me as usize]; let mut good = !body().any(|i| i.def().is_some_and(|d| top(&up, d) == me)); let mut n = 0;
                for i in body() { if let I::Push(l, v, _) = i { n += 1; good &= *v != x && (*l == x || top(&up, *l) != me); if *l == x { continue } } i.uses(|u| good &= top(&up, u) != me); if open { good &= !matches!(i, I::Call(..) | I::CallV(..) | I::Rt(..) | I::Len(..) | I::Ptr(..) | I::Drop(..) | I::Uniq(..) | I::Own(..) | I::Push(..) if !matches!(i, I::Push(l, ..) if *l == x)) } }
                let pres: Vec<u32> = s.preds[l.head as usize].iter().copied().filter(|p| !l.latch.contains(p)).collect(); if !good || n > 4 || pres.is_empty() || pres.iter().any(|p| f.blocks[*p as usize].iter().any(|i| matches!(i, I::Rt(_, g, a, _) if *g == w.fill && a[0] == x))) || pres.iter().any(|p| !matches!(f.blocks[*p as usize].last(), Some(I::Jmp(_)))) { continue }
                let (len, cap, ptr, one, c) = (f.regs, f.regs + 1, f.regs + 2, f.regs + 3, f.regs + 4); f.regs += 5; let look = [I::Len(len, x), I::Cap(cap, x), I::Ptr(ptr, x)];
                for p in pres { let b = &mut f.blocks[p as usize]; let j = b.pop().unwrap(); b.extend(look.iter().cloned()); b.push(j) } f.blocks[0].insert(0, I::Const(one, 1));
                for b in &inside { for t in next(&f.blocks[*b]) { if !l.body[t as usize] { let n = f.blocks.len() as u32; f.blocks.push(vec![I::SetLen(x, len), I::Jmp(t)]); f.blocks[*b].last_mut().unwrap().retarget(|r| if *r == t { *r = n }) } } }
                for b in inside { let mut at = b; while let Some(k) = f.blocks[at].iter().position(|i| matches!(i, I::Push(l, ..) if *l == x)) {
                    let rest = f.blocks[at].split_off(k + 1); let Some(I::Push(_, v, e)) = f.blocks[at].pop() else { unreachable!() }; let q = f.blocks.len() as u32; f.blocks[at].extend([I::Cmp(Op::Ge, NK::I(IK::U64), c, len, cap), I::Br(c, q, q + 1)]);
                    let mut slow = vec![I::SetLen(x, len), I::Push(x, v, e)]; slow.extend(look.iter().cloned()); slow.push(I::Jmp(q + 2)); f.blocks.push(slow); f.blocks.push(vec![I::St(ptr, len, v, e), I::Bits(BO::Step, IK::I64, len, len, one), I::Jmp(q + 2)]); f.blocks.push(rest); at = q as usize + 2;
                } }
                tidy(&mut f.blocks); continue 'again
            }
        }
        return
    }
}
/// A block that decides something which one of the ways to it already knows is copied for that way, without the decision.
fn thread(f: &mut IFn) -> bool {
    let s = Shape::new(&f.blocks); let heads: HashSet<u32> = s.loops.iter().map(|l| l.head).collect(); let n = f.blocks.len(); let mut any = false;
    for p in 0..n as u32 { for t in next(&f.blocks[p as usize]) {
        let c = &f.blocks[t as usize]; if heads.contains(&t) || s.preds[t as usize].len() < 2 || c.len() > 12 || !matches!(c.last(), Some(I::Br(..) | I::Switch(..))) || f.blocks.len() > n + 200 { continue }
        // (value, tag) of registers, as far as the last blocks tell
        let mut k: HashMap<V, (Option<i64>, Option<i64>)> = HashMap::new();
        fn see(k: &mut HashMap<V, (Option<i64>, Option<i64>)>, i: &I) { let Some(d) = i.def() else { return }; let v = match i { I::Const(_, v) => (Some(*v), if *v & 1 == 1 { Some(*v >> 1) } else { None }), I::New(_, t, _, _) => (None, Some(*t as i64)), I::Mov(_, a) | I::Uniq(_, a, _) => k.get(a).copied().unwrap_or_default(), I::Tag(_, a) => (k.get(a).and_then(|x| x.1), None), I::Not(_, a) => (k.get(a).and_then(|x| x.0).map(|v| (v == 0) as i64), None),
            I::Cmp(op, nk, _, a, b) => (k.get(a).and_then(|x| x.0).zip(k.get(b).and_then(|x| x.0)).map(|(x, y)| vm::cmp(*op, *nk, x as u64, y as u64) as i64), None), _ => (None, None) }; k.insert(d, v); }
        for i in &f.blocks[p as usize] { see(&mut k, i) }
        if let Some(I::Br(c, y, n)) = f.blocks[p as usize].last() { if y != n { if *n == t { k.insert(*c, (Some(0), None)); } else { k.insert(*c, (Some(1), None)); } } }
        for i in c { see(&mut k, i) }
        let go = match c.last().unwrap() { I::Br(x, y, n) => k.get(x).and_then(|x| x.0).map(|v| if v != 0 { *y } else { *n }), I::Switch(x, lo, to, no) => k.get(x).and_then(|x| x.0).map(|v| v.checked_sub(*lo).and_then(|i| to.get(usize::try_from(i).ok()?).copied()).unwrap_or(*no)), _ => None };
        if let Some(go) = go { let mut c = c.clone(); c.pop(); c.push(I::Jmp(go)); let new = f.blocks.len() as u32; f.blocks.push(c); f.blocks[p as usize].last_mut().unwrap().retarget(|x| if *x == t { *x = new }); any = true }
    } }
    if any { tidy(&mut f.blocks) } any
}

// ---- every register written once
/// Other objects than `x` for certain: at different places of one list, and each of them with one owner.
fn others(x: V, look: &dyn Fn(&Key) -> Option<V>, m: &[u32; KINDS], places: &HashMap<(V, u8), std::collections::BTreeSet<i64>>, konst: &HashMap<i64, V>) -> Vec<V> {
    let one = |v: V| look(&(15, v as u64, m[OWNERS] as u64, 0)).is_some(); if !one(x) { return vec![] }
    for ((p, _), js) in places.iter().filter(|p| p.0.1 == 0 && p.1.len() <= 16) { let mut all: Vec<V> = js.iter().filter_map(|j| look(&(14, *p as u64, *konst.get(j)? as u64, m[ELEM] as u64))).collect(); if all.contains(&x) { all.retain(|y| *y != x && one(*y)); return all } } vec![]
}
struct Phi { d: V, a: Vec<V> }
struct Ssa<'a> { w: &'a World, b: Blocks, phi: Vec<Vec<Phi>>, s: Shape, n: V, params: V, konst: HashMap<i64, V>, def: Vec<Option<(u32, I)>>, moved: u64 }
type Key = (u8, u64, u64, u64);
// kinds of memory: heads of lists and texts, elements by size, fields by position, and how many owners things have
const HEAD: usize = 0; const ELEM: usize = 1; const FIELD: usize = 8; const FIELDS: usize = 24; const OWNERS: usize = 32; const KINDS: usize = 33;
fn field(i: u32) -> usize { FIELD + (i as usize).min(FIELDS - 1) }

impl<'a> Ssa<'a> {
    fn new(f: &mut IFn, w: &'a World) -> Self {
        // room before every loop, for what can be done once
        let s = Shape::new(&f.blocks); let heads: Vec<(u32, Vec<u32>)> = s.loops.iter().map(|l| (l.head, l.latch.clone())).collect();
        for (h, latch) in heads { let out: Vec<u32> = s.preds[h as usize].iter().copied().filter(|p| !latch.contains(p)).collect(); let n = f.blocks.len() as u32; f.blocks.push(vec![I::Jmp(h)]); for p in out { let l = f.blocks[p as usize].last_mut().unwrap(); l.retarget(|t| if *t == h { *t = n }) } if h == 0 { unreachable!("a loop at the entry") } }
        order(&mut f.blocks); let s = Shape::new(&f.blocks); let n = f.blocks.len(); let live = live_in(&f.blocks, f.regs);
        // where two values of one register meet
        let mut df = vec![vec![]; n]; for b in 0..n { if s.preds[b].len() > 1 { for &p in &s.preds[b] { let mut r = p; while r != s.idom[b] { if !df[r as usize].contains(&(b as u32)) { df[r as usize].push(b as u32) } r = s.idom[r as usize] } } } }
        let mut at: Vec<Vec<u32>> = vec![vec![]; f.regs as usize]; for (b, c) in f.blocks.iter().enumerate() { for i in c { if let Some(d) = i.def() { if at[d as usize].last() != Some(&(b as u32)) { at[d as usize].push(b as u32) } } } }
        let mut phi: Vec<Vec<Phi>> = (0..n).map(|_| vec![]).collect(); let mut of: Vec<Vec<V>> = vec![vec![]; n];
        for r in 0..f.regs { let mut st = at[r as usize].clone(); if r < f.params { st.push(0) } if st.len() < 2 && r >= f.params && st.iter().all(|b| !s.loops.iter().any(|l| l.body[*b as usize])) { continue } while let Some(b) = st.pop() { for &t in &df[b as usize] { if live[t as usize][r as usize / 64] >> (r % 64) & 1 == 1 && !of[t as usize].contains(&r) { of[t as usize].push(r); phi[t as usize].push(Phi { d: 0, a: vec![0; s.preds[t as usize].len()] }); st.push(t) } } } }
        let mut me = Ssa { w, b: std::mem::take(&mut f.blocks), phi, s, n: f.params, params: f.params, konst: HashMap::new(), def: vec![], moved: f.moved };
        let undef = me.konst(0); let mut now: Vec<V> = (0..f.regs).map(|r| if r < f.params { r } else { undef }).collect();
        let mut kids = vec![vec![]; n]; for i in 1..n { kids[me.s.idom[i] as usize].push(i as u32) }
        enum Go { In(u32), Back(Vec<(V, V)>) } let mut st = vec![Go::In(0)];
        while let Some(g) = st.pop() { match g { Go::Back(u) => for (r, o) in u.into_iter().rev() { now[r as usize] = o }, Go::In(b) => {
            let mut undo = vec![]; let bi = b as usize; for (k, r) in of[bi].iter().enumerate() { let d = me.n; me.n += 1; me.phi[bi][k].d = d; undo.push((*r, now[*r as usize])); now[*r as usize] = d }
            let mut n2 = me.n; for i in &mut me.b[bi] { let mut old = None; i.change(|u| *u = now[*u as usize], |d| { old = Some(*d); *d = n2; }); if let Some(r) = old { undo.push((r, now[r as usize])); now[r as usize] = n2; n2 += 1 } } me.n = n2;
            for t in next(&me.b[bi]) { let k = me.s.preds[t as usize].iter().position(|p| *p == b).unwrap(); for (j, r) in of[t as usize].iter().enumerate() { me.phi[t as usize][j].a[k] = now[*r as usize] } }
            st.push(Go::Back(undo)); for k in &kids[bi] { st.push(Go::In(*k)) }
        } } }
        me
    }
    fn konst(&mut self, v: i64) -> V { number(&mut self.konst, &mut self.n, v) }
    fn run(mut self, f: &mut IFn, last: bool) {
        self.values(); self.values();
        if !without("hoist") && self.hoist_uniq() { self.values(); for _ in 0..4 { if !self.hoist_uniq() { break } self.values() } self.values() }
        if !without("count") { self.count() } if !without("hoist") { self.hoist() }
        self.values(); self.sweep(); if last && !without("pack") { self.pack() } self.out(f)
    }
    fn index(&mut self) { let mut d = vec![None; self.n as usize]; for (v, r) in &self.konst { d[*r as usize] = Some((0, I::Const(*r, *v))) } for (b, c) in self.b.iter().enumerate() { for i in c { if let Some(x) = i.def() { d[x as usize] = Some((b as u32, i.clone())) } } } self.def = d }
    fn d(&self, v: V) -> Option<&I> { self.def.get(v as usize)?.as_ref().map(|x| &x.1) }
    fn k(&self, v: V) -> Option<i64> { if let Some(I::Const(_, k)) = self.d(v) { Some(*k) } else { None } }

    /// Values that may get another owner, or whose object somebody else may already hold. A value that goes on under a new
    /// name (`Uniq`, a meeting of ways) is not used under the old one any more, so what happens later does not count here.
    fn shared(&self) -> Vec<bool> {
        let mut bad = vec![false; self.n as usize];
        for i in self.b.iter().flatten() { match i {
            I::Get(..) | I::Len(..) | I::Ptr(..) | I::Tag(..) | I::Drop(..) | I::Uniq(..) => {} I::Put(_, _, v) | I::Push(_, v, _) => bad[*v as usize] = true,
            I::Rt(_, f, ..) if self.w.calm[*f as usize] || self.w.reads[*f as usize] => {} I::Rt(_, f, a, _) if !self.w.keeps[*f as usize] && self.w.changes[*f as usize] => a[1..].iter().for_each(|x| bad[*x as usize] = true),
            i => i.uses(|u| bad[u as usize] = true),
        } }
        let ph: Vec<(V, V)> = self.phi.iter().flatten().flat_map(|p| p.a.iter().map(|a| (p.d, *a))).collect(); let mut again = true;
        while again { again = false; for (d, x) in &ph { if bad[*x as usize] && !bad[*d as usize] && self.k(*x).is_none() { bad[*d as usize] = true; again = true } } }
        bad
    }
    /// Values that are the only name of an object with one owner.
    fn alone(&self) -> Vec<bool> {
        let bad = self.shared(); let mut a: Vec<bool> = (0..self.n).map(|v| !bad[v as usize] && match self.d(v) { Some(I::New(..) | I::Uniq(..)) => true, Some(I::Rt(_, f, ..)) => self.w.fresh[*f as usize], _ => false }).collect();
        for p in self.phi.iter().flatten() { a[p.d as usize] = !bad[p.d as usize] } let mut again = true;
        while again { again = false; for p in self.phi.iter().flatten() { if a[p.d as usize] && p.a.iter().any(|x| !a[*x as usize]) { a[p.d as usize] = false; again = true } } } a
    }
    /// The kinds of memory that an instruction changes.
    fn kills(&self, i: &I) -> u64 { match i { I::Push(..) => 1 << HEAD, I::St(_, _, _, e) => 1 << (ELEM + *e as usize), I::Put(_, i, _) => 1 << field(*i), I::Rt(_, f, ..) => if self.w.changes[*f as usize] { u64::MAX } else if self.w.calm[*f as usize] { 0 } else { 1 << OWNERS }, I::Dup(..) | I::Call(..) | I::CallV(..) => 1 << OWNERS, _ => 0 } }

    /// Lists whose length is a known number wherever somebody asks for it: made with that many elements, and changed only by
    /// adding, once and before all questions.
    fn sizes(&self) -> HashMap<V, i64> {
        let mut o = HashMap::new(); if without("sizes") || !self.b.iter().flatten().any(|i| matches!(i, I::Len(..))) { return o }
        let mut up: Vec<V> = (0..self.n).collect(); fn top(up: &[V], mut v: V) -> V { while up[v as usize] != v { v = up[v as usize] } v } let mut join = |a: V, b: V| { let (a, b) = (top(&up, a), top(&up, b)); up[a as usize] = b };
        for p in self.phi.iter().flatten() { for a in &p.a { join(p.d, *a) } } for i in self.b.iter().flatten() { if let I::Uniq(d, x, _) | I::Mov(d, x) = i { join(*d, *x) } }
        let n = self.n as usize; let mut size: Vec<Option<i64>> = vec![None; n]; let mut bad = vec![false; n]; let mut more: Vec<Vec<(u32, usize)>> = vec![vec![]; n]; let mut ask: Vec<Vec<(u32, usize)>> = vec![vec![]; n]; let same: HashSet<V> = self.phi.iter().flatten().map(|p| p.d).chain(self.b.iter().flatten().filter_map(|i| if let I::Uniq(d, ..) | I::Mov(d, _) = i { Some(*d) } else { None })).collect();
        for v in 0..self.params { bad[top(&up, v) as usize] = true } for r in self.konst.values() { bad[top(&up, *r) as usize] = true }
        for (b, c) in self.b.iter().enumerate() { for (k, i) in c.iter().enumerate() {
            if let Some(d) = i.def() { if !same.contains(&d) { let t = top(&up, d) as usize; let s = match i { I::Rt(_, g, a, _) if *g == self.w.list => Some(a.len() as i64 - 1), I::Rt(_, g, a, _) if *g == self.w.filled => self.k(a[0]).filter(|n| (0..1 << 40).contains(n)), _ => None }; if s.is_none() || size[t].is_some_and(|x| Some(x) != s) { bad[t] = true } size[t] = s } }
            match i { I::Len(_, x) => ask[top(&up, *x) as usize].push((b as u32, k)), I::Push(x, v, _) => { more[top(&up, *x) as usize].push((b as u32, k)); bad[top(&up, *v) as usize] = true }
                // inside of something else it can be reached and changed under another name
                I::Put(_, _, v) | I::St(_, _, v, _) | I::Out(_, v) => bad[top(&up, *v) as usize] = true, I::New(_, _, _, a) => for x in a { bad[top(&up, *x) as usize] = true }, I::Rt(_, g, a, _) if self.w.keeps[*g as usize] => for x in a { bad[top(&up, *x) as usize] = true }, I::Rt(_, g, a, _) if self.w.changes[*g as usize] && !self.w.stays.contains(g) => bad[top(&up, a[0]) as usize] = true, I::CallV(_, _, a) => for x in a { bad[top(&up, *x) as usize] = true }, I::Call(_, g, a) => for (j, x) in a.iter().enumerate() { if self.w.moved[*g as usize] >> j.min(63) & 1 == 1 { bad[top(&up, *x) as usize] = true } }, _ => {} }
        } }
        for v in 0..self.n { let t = top(&up, v) as usize; let Some(s) = size[t] else { continue }; if bad[t] || ask[t].is_empty() || !more[t].iter().all(|(b, k)| !self.s.loops.iter().any(|l| l.body[*b as usize]) && ask[t].iter().all(|(c, j)| if b == c { k < j } else { self.s.dom(*b, *c) })) { continue } o.insert(v, s + more[t].len() as i64); }
        o
    }
    /// Calculates what is known already, and never the same thing twice.
    fn values(&mut self) {
        self.index(); let sizes = self.sizes(); let alone = if without("uniq") { vec![false; self.n as usize] } else { self.alone() }; let nb = self.b.len(); let mut rep: Vec<V> = (0..self.n).collect();
        let mut have: HashMap<Key, Vec<(u32, V)>> = HashMap::new(); let mut facts: HashMap<V, Vec<(u32, bool)>> = HashMap::new(); let mut vout: Vec<Option<[u32; KINDS]>> = vec![None; nb]; let mut ver = 1u32; let mut places: HashMap<(V, u8), std::collections::BTreeSet<i64>> = HashMap::new();
        let lk: HashMap<u32, u64> = self.s.loops.iter().map(|l| (l.head, self.b.iter().enumerate().filter(|b| l.body[b.0]).flat_map(|b| b.1).fold(0, |m, i| m | self.kills(i)))).collect();
        fn find(rep: &[V], mut v: V) -> V { while rep[v as usize] != v { v = rep[v as usize] } v }
        for b in 0..nb as u32 {
            let bi = b as usize; let mut m: Option<[u32; KINDS]> = None; let mut open = false;
            for p in &self.s.preds[bi] { match (&mut m, &vout[*p as usize]) { (_, None) => open = true, (m @ None, Some(v)) => *m = Some(*v), (Some(m), Some(v)) => for k in 0..KINDS { if m[k] != v[k] { m[k] = 0 } } } }
            let mut m = m.unwrap_or([1; KINDS]); if open { let kill = lk.get(&b).copied().unwrap_or(u64::MAX); for (k, m) in m.iter_mut().enumerate() { if kill >> k & 1 == 1 { *m = 0 } } } for m in &mut m { if *m == 0 { ver += 1; *m = ver } }
            // one way in: the condition of the branch is known here
            if let [p] = self.s.preds[bi][..] { if let Some(I::Br(c, y, n)) = self.b[p as usize].last() { if y != n { let c = find(&rep, *c); let v = *y == b; facts.entry(c).or_default().push((b, v)); if let Some(I::Not(_, x)) = self.d(c) { facts.entry(find(&rep, *x)).or_default().push((b, !v)) } } } }
            let mut keep = vec![]; for mut p in std::mem::take(&mut self.phi[bi]) { for a in &mut p.a { *a = find(&rep, *a) } let mut one = None; let mut many = false; for a in &p.a { if *a == p.d { continue } match one { None => one = Some(*a), Some(o) if o != *a => many = true, _ => {} } } if !many { if let Some(o) = one { rep[p.d as usize] = o; continue } } keep.push(p) } 
            let mut seen: HashMap<Vec<V>, V> = HashMap::new(); keep.retain(|p| match seen.get(&p.a) { Some(o) => { rep[p.d as usize] = *o; false } None => { seen.insert(p.a.clone(), p.d); true } }); self.phi[bi] = keep;
            let mut out = Vec::with_capacity(self.b[bi].len()); let mut wrote: HashMap<(V, u32), usize> = HashMap::new(); let mut dead: Vec<usize> = vec![];
            for mut i in std::mem::take(&mut self.b[bi]) {
                // asked with the name in the program: another name for the same object may be shared later
                let single = if let I::Uniq(_, x, _) = &i { alone.get(*x as usize) == Some(&true) } else { false };
                i.change(|u| *u = find(&rep, *u), |_| {}); if let Some(d) = i.def() { self.def[d as usize] = Some((b, i.clone())) }
                let look = |have: &HashMap<Key, Vec<(u32, V)>>, k: &Key| have.get(k).and_then(|l| l.iter().rev().find(|x| self.s.dom(x.0, b)).map(|x| x.1));
                let known = |v: V| facts.get(&v).and_then(|l| l.iter().rev().find(|x| self.s.dom(x.0, b)).map(|x| x.1));
                if let I::Br(c, ..) = &mut i { if let Some(v) = known(*c) { let k = number(&mut self.konst, &mut self.n, v as i64); if k as usize >= rep.len() { rep.push(k); self.def.push(Some((0, I::Const(k, v as i64)))) } *c = k } }
                // the difference of two numbers that are not below zero always fits
                if let I::Arith(Op::Sub, nk, d, x, y, _) = &i { if *nk == NK::I(IK::I64) && !without("less") { let zero = self.konst.get(&0).copied(); let up = |v: V| self.positive(v, &mut vec![]) || zero.is_some_and(|z| look(&have, &cmp_key(Op::Lt, *nk, z, v)).and_then(known) == Some(true) || look(&have, &cmp_key(Op::Le, *nk, z, v)).and_then(known) == Some(true)); if up(*x) && up(*y) { i = I::Bits(BO::Sub, IK::I64, *d, *x, *y) } } }
                // same value as something else, or a number
                enum R { Same(V), Num(i64), Key(Key), Keep, Gone } let kk = |v: V| self.k(v);
                let r = match &mut i {
                    I::Const(_, v) => R::Num(*v), I::Mov(_, s) => R::Same(*s), I::Str(_, s) => R::Key((1, *s as u64, 0, 0)),
                    I::Arith(op, nk, _, x, y, _) => {
                        let (a, c) = (kk(*x), kk(*y)); let one = if *nk == NK::F { 1f64.to_bits() as i64 } else { 1 }; let int = *nk != NK::F;
                        if let (Some(a), Some(c)) = (a, c) { match vm::arith(*op, *nk, a as u64, c as u64) { Ok(v) if int || !f64::from_bits(v).is_nan() => R::Num(v as i64), _ => R::Keep } }
                        else if matches!(op, Op::Mul | Op::Div) && c == Some(one) || int && matches!(op, Op::Add | Op::Sub) && c == Some(0) { R::Same(*x) } else if *op == Op::Mul && a == Some(one) || int && *op == Op::Add && a == Some(0) { R::Same(*y) }
                        else { if int && matches!(op, Op::Add | Op::Mul) && (a.is_some() || c.is_none() && *x > *y) { std::mem::swap(x, y) } R::Key((2, (*op as u64) << 8 | nk_code(*nk), *x as u64, *y as u64)) }
                    }
                    I::Cmp(op, nk, d, x, y) => {
                        let int = *nk != NK::F; if let (Some(a), Some(c)) = (kk(*x), kk(*y)) { R::Num(vm::cmp(*op, *nk, a as u64, c as u64) as i64) } else if int && x == y { R::Num(matches!(op, Op::Eq | Op::Le | Op::Ge) as i64) } else {
                            let me = cmp_key(*op, *nk, *x, *y); let v = look(&have, &me); if let Some(k) = v.and_then(known) { R::Num(k as i64) } else if let Some(k) = if int { look(&have, &cmp_key(negate(*op), *nk, *x, *y)).and_then(known) } else { None } { R::Num(!k as i64) } else {
                                // 0 <= i < n in one compare without a sign; the sign is often known
                                let less = *op == Op::Lt && *nk == NK::I(IK::U64) && self.less(*x, *y, b, &look, &known, &have, &rep); let _ = d; if less { R::Num(1) } else { R::Key(me) } }
                        }
                    }
                    I::Not(d, x) => match (kk(*x), self.d(*x)) { (Some(v), _) => R::Num((v == 0) as i64), (_, Some(I::Cmp(op, nk, _, a, c))) if *nk != NK::F || matches!(op, Op::Eq | Op::Ne) => { let (op, nk, d, a, c) = (negate(*op), *nk, *d, find(&rep, *a), find(&rep, *c)); i = I::Cmp(op, nk, d, a, c); R::Key(cmp_key(op, nk, a, c)) } _ => R::Key((4, *x as u64, 0, 0)) },
                    I::Neg(nk, _, x, _) => match (kk(*x), *nk) { (Some(v), NK::F) => R::Num((-f64::from_bits(v as u64)).to_bits() as i64), (Some(v), nk) => match vm::arith(Op::Sub, nk, 0, v as u64) { Ok(v) => R::Num(v as i64), _ => R::Keep }, _ => R::Key((5, nk_code(*nk), *x as u64, 0)) },
                    I::Conv(a, t, _, x, _) => if fits(*a, *t) { R::Same(*x) } else if let Some(v) = kk(*x) { match vm::conv(*a, *t, v as u64) { Ok(v) => R::Num(v as i64), _ => R::Keep } } else { R::Key((6, nk_code(*a) << 8 | nk_code(*t), *x as u64, 0)) },
                    I::Bits(o, k, _, x, y) => { let (a, c) = (kk(*x), kk(*y)); if let (Some(a), Some(c)) = (a, c) { R::Num(vm::bits(*o, *k, a as u64, c as u64) as i64) } else if matches!(o, BO::Add | BO::Sub | BO::Or | BO::Xor | BO::Shl | BO::Shr) && c == Some(0) { R::Same(*x) } else { if matches!(o, BO::And | BO::Or | BO::Xor | BO::Add | BO::Mul) && (a.is_some() || c.is_none() && *x > *y) { std::mem::swap(x, y) } let o = if *o == BO::Step { BO::Add } else { *o }; R::Key((7, (o as u64) << 8 | nk_code(NK::I(*k)), *x as u64, *y as u64)) } }
                    I::Float(o, _, x) => R::Key((8, *o as u64, *x as u64, 0)),
                    I::Get(_, x, f) => R::Key((9, *x as u64, *f as u64, m[field(*f)] as u64)),
                    I::Tag(_, x) => { let x = self.root(*x, &rep); match self.d(x) { Some(I::New(_, t, _, _)) => R::Num(*t as i64), Some(I::Const(_, v)) if *v & 1 == 1 => R::Num(*v >> 1), _ => R::Key((10, x as u64, 0, 0)) } }
                    I::Len(_, x) => if let Some(n) = sizes.get(x) { R::Num(*n) } else { R::Key((11, *x as u64, m[HEAD] as u64, 0)) }, I::Ptr(_, x) => R::Key((12, *x as u64, m[HEAD] as u64, 0)),
                    I::Chk(x, n, _) => if look(&have, &(13, *x as u64, *n as u64, 0)).is_some() || matches!((kk(*x), kk(*n)), (Some(a), Some(c)) if (a as u64) < c as u64) || self.less(*x, *n, b, &look, &known, &have, &rep) { R::Gone } else { have.entry((13, *x as u64, *n as u64, 0)).or_default().push((b, 0)); R::Keep },
                    I::Ld(_, p, x, e) => { if let Some(me) = kk(*x) { places.entry((*p, *e)).or_default().insert(me); } R::Key((14, *p as u64 | (*e as u64) << 32, *x as u64, m[ELEM + *e as usize] as u64)) }
                    I::St(p, x, v, e) => { let k = |m: u32| (14, *p as u64 | (*e as u64) << 32, *x as u64, m as u64); let q = ELEM + *e as usize; if look(&have, &k(m[q])) == Some(*v) { R::Gone } else {
                        // the other known places of the same list keep what they have
                        let rest: Vec<(i64, V)> = match kk(*x) { Some(me) => places.get(&(*p, *e)).into_iter().flatten().filter(|j| **j != me).filter_map(|j| { let r = self.konst.get(j)?; look(&have, &(14, *p as u64 | (*e as u64) << 32, *r as u64, m[q] as u64)).map(|v| (*j, v)) }).collect(), None => vec![] };
                        ver += 1; m[q] = ver; for (j, v) in rest { have.entry((14, *p as u64 | (*e as u64) << 32, self.konst[&j] as u64, ver as u64)).or_default().push((b, v)) } if let Some(me) = kk(*x) { places.entry((*p, *e)).or_default().insert(me); } have.entry(k(ver)).or_default().push((b, *v)); R::Keep } }
                    I::Put(x, f, v) => { let o = *x as u64; let q = field(*f); if look(&have, &(9, o, *f as u64, m[q] as u64)) == Some(*v) { R::Gone } else {
                        // objects with one owner at different places of one list are different objects: they keep what they have
                        let rest: Vec<(V, V)> = others(*x, &|k| look(&have, k), &m, &places, &self.konst).into_iter().filter_map(|y| Some((y, look(&have, &(9, y as u64, *f as u64, m[q] as u64))?))).collect();
                        // what was written there before was never read
                        if let Some(at) = wrote.insert((*x, *f), out.len()) { dead.push(at) }
                        ver += 1; m[q] = ver; for (y, v) in rest { have.entry((9, y as u64, *f as u64, ver as u64)).or_default().push((b, v)) } have.entry((9, o, *f as u64, ver as u64)).or_default().push((b, *v)); R::Keep } }
                    I::New(d, _, _, a) => { for (f, v) in a.iter().enumerate() { have.entry((9, *d as u64, f as u64, m[field(f as u32)] as u64)).or_default().push((b, *v)) } R::Keep }
                    I::Uniq(d, x, _) => if kk(*x).is_some() || single || !without("uniq") && look(&have, &(15, *x as u64, m[OWNERS] as u64, 0)).is_some() { R::Same(*x) } else {
                        // what is known about the inside of the old object is true for the new one, until one of them changes
                        let mut ks: Vec<(Key, Key)> = (0..FIELDS as u64).map(|f| { let v = m[field(f as u32)] as u64; ((9, *x as u64, f, v), (9, *d as u64, f, v)) }).collect(); ks.push(((11, *x as u64, m[HEAD] as u64, 0), (11, *d as u64, m[HEAD] as u64, 0)));
                        for (o, n) in ks { if let Some(v) = look(&have, &o) { have.entry(n).or_default().push((b, v)) } }
                        // whoever is known to have one owner was reached through others that have one, so none of them is copied here
                        have.entry((15, *d as u64, m[OWNERS] as u64, 0)).or_default().push((b, 0)); R::Keep },
                    I::Dup(x, _) | I::Drop(x, _) if kk(*x).is_some() => R::Gone,
                    I::CallV(d, f, a) => { ver += 1; m[OWNERS] = ver; if let Some(I::New(_, t, _, _)) = self.d(*f) { let mut v = vec![*f]; v.append(a); i = I::Call(*d, *t, v) } R::Keep }
                    i => { let k = self.kills(i); if k != 0 { ver += 1; for (j, m) in m.iter_mut().enumerate() { if k >> j & 1 == 1 { *m = ver } } } R::Keep }
                };
                // who may read what was written last
                if !wrote.is_empty() && !matches!(r, R::Same(_) | R::Num(_) | R::Gone) { match &i {
                    I::Get(_, x, f) => if !matches!(&r, R::Key(k) if look(&have, k).is_some()) { let o = others(*x, &|k| look(&have, k), &m, &places, &self.konst); wrote.retain(|(y, g), _| g != f || o.contains(y)) }
                    I::Put(..) | I::Const(..) | I::Arith(..) | I::Cmp(..) | I::Bits(..) | I::Float(..) | I::Not(..) | I::Neg(..) | I::Conv(..) | I::Chk(..) | I::Len(..) | I::Ptr(..) | I::Ld(..) | I::St(..) | I::Str(..) | /* copies only what has several owners, and nobody writes to that */ I::Uniq(..) => {} _ => wrote.clear() } }
                match r {
                    R::Same(v) => rep[i.def().unwrap() as usize] = v,
                    R::Num(v) => { let d = i.def().unwrap(); let k = number(&mut self.konst, &mut self.n, v); if k as usize >= rep.len() { rep.push(k); self.def.push(Some((0, I::Const(k, v)))) } rep[d as usize] = k }
                    R::Key(k) => { let d = i.def().unwrap(); if let Some(v) = look(&have, &k) { rep[d as usize] = v } else { have.entry(k).or_default().push((b, d)); self.def[d as usize] = Some((b, i.clone())); out.push(i) } }
                    R::Keep => { if let Some(d) = i.def() { self.def[d as usize] = Some((b, i.clone())) } out.push(i) } R::Gone => {}
                }
            }
            dead.sort_unstable(); for k in dead.into_iter().rev() { out.remove(k); } self.b[bi] = out; vout[bi] = Some(m)
        }
        for c in &mut self.b { for i in c { i.change(|u| *u = find(&rep, *u), |_| {}) } }
        for b in 0..nb { let mut ph = std::mem::take(&mut self.phi[b]); for p in &mut ph { for (a, q) in p.a.iter_mut().zip(&self.s.preds[b]) { *a = find(&rep, *a);
            // the condition of the branch that leads here
            let mut k = facts.get(a).and_then(|l| l.iter().rev().find(|x| self.s.dom(x.0, *q)).map(|x| x.1)); if let Some(I::Br(c, y, n)) = self.b[*q as usize].last() { if c == a && y != n { k = Some(*y == b as u32) } } if let Some(k) = k { *a = number(&mut self.konst, &mut self.n, k as i64) } } } self.phi[b] = ph }
    }
    /// The object before it was made unshared: its tag is the same.
    fn root(&self, mut v: V, rep: &[V]) -> V { while let Some(I::Uniq(_, x, _)) = self.d(v) { v = *x; while rep[v as usize] != v { v = rep[v as usize] } } v }
    /// `i` is certainly a place inside a list of `n` elements.
    fn less(&self, i: V, n: V, b: u32, look: &dyn Fn(&HashMap<Key, Vec<(u32, V)>>, &Key) -> Option<V>, known: &dyn Fn(V) -> Option<bool>, have: &HashMap<Key, Vec<(u32, V)>>, rep: &[V]) -> bool {
        let k = NK::I(IK::I64); let find = |mut v: V| { while rep[v as usize] != v { v = rep[v as usize] } v }; if !self.positive(i, &mut vec![]) { return false }
        if look(have, &cmp_key(Op::Lt, k, i, n)).and_then(known) == Some(true) || look(have, &cmp_key(Op::Ge, k, i, n)).and_then(known) == Some(false) { return true }
        // the counter of a loop: every way to its start has just compared it
        let Some(h) = self.phi.iter().position(|p| p.iter().any(|p| p.d == i)) else { return false }; let a = &self.phi[h].iter().find(|p| p.d == i).unwrap().a; if !self.s.dom(h as u32, b) { return false }
        self.s.preds[h].iter().zip(a).all(|(p, a)| { let a = find(*a); let (mut t, mut to) = (*p, h as u32);
            if let (Some(x), Some(y)) = (self.k(a), self.k(n)) { return x < y }
            for _ in 0..8 { match self.b[t as usize].last() { Some(I::Br(c, y, z)) if y != z => { let yes = *y == to; return match self.d(find(*c)) { Some(I::Cmp(op, nk, _, x, m)) => { let (x, m) = (find(*x), find(*m)); *nk == k && (x == a && m == n && (*op == Op::Lt && yes || *op == Op::Ge && !yes) || x == n && m == a && (*op == Op::Gt && yes || *op == Op::Le && !yes)) } _ => false } } Some(I::Jmp(_)) => { let [q] = self.s.preds[t as usize][..] else { return false }; to = t; t = q } _ => return false } } false })
    }
    /// Never below zero.
    fn positive(&self, v: V, seen: &mut Vec<V>) -> bool {
        if seen.contains(&v) { return true } if seen.len() > 24 { return false }
        match self.d(v) { Some(i) => match i { I::Const(_, k) => *k >= 0, I::Len(..) | I::Tag(..) | I::Cmp(..) => true, I::Ld(_, _, _, e) => matches!(*e, zurvan_core::ek::U8 | zurvan_core::ek::U16 | zurvan_core::ek::U32), I::Bits(BO::Step, _, _, x, _) => { seen.push(v); self.positive(*x, seen) }
                I::Bits(BO::And, _, _, x, y) => { seen.push(v); let n = seen.len(); self.positive(*x, seen) || { seen.truncate(n); self.positive(*y, seen) } } I::Arith(Op::Add | Op::Mul | Op::Div, NK::I(k), _, x, y, _) if *k != IK::U64 => { seen.push(v); self.positive(*x, seen) && self.positive(*y, seen) } I::Arith(Op::Rem, NK::I(k), _, x, _, _) if *k != IK::U64 => { seen.push(v); self.positive(*x, seen) } I::Conv(NK::I(IK::U8 | IK::U16 | IK::U32), NK::I(_), ..) => true, _ => false },
            None => match self.phi.iter().flatten().find(|p| p.d == v) { Some(p) => { seen.push(v); p.a.iter().all(|a| self.positive(*a, seen)) } None => false } }
    }

    fn pre(&self, l: &Loop) -> Option<u32> { let mut o = self.s.preds[l.head as usize].iter().filter(|p| !l.latch.contains(p)); let p = *o.next()?; if o.next().is_some() || !matches!(self.b[p as usize].last(), Some(I::Jmp(_))) { return None } Some(p) }
    /// A list that a loop changes again and again is made unshared once, before the loop.
    fn hoist_uniq(&mut self) -> bool {
        self.index(); let (bad, alone) = (self.shared(), self.alone()); let mut plan = vec![]; let of: HashMap<V, (usize, usize)> = self.phi.iter().enumerate().flat_map(|(b, p)| p.iter().enumerate().map(move |(k, p)| (p.d, (b, k)))).collect();
        for l in &self.s.loops {
            let Some(pre) = self.pre(l) else { continue }; let h = l.head as usize; let pk = self.s.preds[h].iter().position(|p| *p == pre).unwrap();
            'phi: for (k, p) in self.phi[h].iter().enumerate() {
                if bad[p.d as usize] || alone[p.a[pk] as usize] || self.k(p.a[pk]).is_some() { continue }
                // everything that this register can be inside the loop comes from itself
                let mut st: Vec<V> = p.a.iter().enumerate().filter(|a| a.0 != pk).map(|a| *a.1).collect(); let mut seen = HashSet::from([p.d]); let mut sure = None;
                while let Some(v) = st.pop() { if !seen.insert(v) { continue } match (self.def[v as usize].as_ref(), of.get(&v)) { (Some((b, I::Uniq(_, x, s))), _) if l.body[*b as usize] => { sure = Some(sure.unwrap_or(true) && *s); st.push(*x) } (_, Some((b, k))) if l.body[*b] => st.extend(&self.phi[*b][*k].a), _ => continue 'phi } }
                if let Some(s) = sure { plan.push((h, k, pk, pre, s)) }
            }
        }
        let any = !plan.is_empty(); for (h, k, pk, pre, s) in plan { let d = self.n; self.n += 1; let x = std::mem::replace(&mut self.phi[h][k].a[pk], d); let c = &mut self.b[pre as usize]; let at = c.len() - 1; c.insert(at, I::Uniq(d, x, s)) } any
    }
    /// What gives the same in every turn of a loop is calculated once, before it.
    fn hoist(&mut self) {
        self.index(); let mut at: Vec<u32> = (0..self.n).map(|v| self.def[v as usize].as_ref().map_or(0, |x| x.0)).collect(); for (b, p) in self.phi.iter().enumerate() { for p in p { at[p.d as usize] = b as u32 } }
        for li in (0..self.s.loops.len()).rev() {
            let l = &self.s.loops[li]; let Some(pre) = self.pre(l) else { continue }; let kill = self.b.iter().enumerate().filter(|b| l.body[b.0]).flat_map(|b| b.1).fold(0, |m, i| m | self.kills(i));
            let exits: Vec<u32> = (0..self.b.len() as u32).filter(|b| l.body[*b as usize] && next(&self.b[*b as usize]).iter().any(|t| !l.body[*t as usize])).collect(); let body: Vec<usize> = (0..self.b.len()).filter(|b| l.body[*b]).collect(); let body_set = l.body.clone(); let head = l.head as usize; let mut up = vec![];
            for b in body {
                // runs in the first turn whatever happens
                let always = exits.iter().all(|e| self.s.dom(b as u32, *e)) && l.latch.iter().all(|e| self.s.dom(b as u32, *e)); let mut quiet = b == head; let mut calm = quiet;
                let c = std::mem::take(&mut self.b[b]); let mut keep = vec![]; let asked = if let [.., I::Cmp(_, NK::I(_), d, ..), I::Br(x, ..)] = &c[..] { if d == x { Some(*d) } else { None } } else { None };
                for i in c {
                    let mut fixed = true; i.uses(|u| fixed &= !body_set[at[u as usize] as usize] || self.konst_def(u));
                    let free = |k: usize| kill >> k & 1 == 0;
                    let go = fixed && match &i { /* one instruction together with its branch; its answer would only take a register */ I::Cmp(_, _, d, ..) if Some(*d) == asked => false, I::Str(..) | I::Cmp(..) | I::Bits(..) | I::Float(..) | I::Not(..) | I::Neg(NK::F, ..) => true, I::Arith(op, NK::F, ..) if *op != Op::Rem => true, I::Conv(a, t, ..) if fits(*a, *t) || *t == NK::F => true, I::Len(..) | I::Ptr(..) => free(HEAD), I::Get(_, _, f) => always && calm && free(field(*f)), I::Tag(..) => always, I::Chk(..) | I::Arith(..) | I::Neg(..) | I::Conv(..) => quiet, I::Ld(_, _, _, e) => always && quiet && free(ELEM + *e as usize), _ => false };
                    if go { if let Some(d) = i.def() { at[d as usize] = pre } up.push(i) } else { // an object from outside the loop has its fields, whatever place of a list is looked at first
                        calm &= matches!(i, I::Chk(..) | I::Arith(..) | I::Uniq(..) | I::Put(..) | I::Get(..) | I::Ld(..) | I::St(..) | I::Len(..) | I::Ptr(..) | I::Cmp(..) | I::Bits(..) | I::Float(..) | I::Not(..) | I::Str(..));
                        quiet &= matches!(i, I::Get(..) | I::Ld(..) | I::Len(..) | I::Ptr(..) | I::Cmp(..) | I::Bits(..) | I::Float(..) | I::Not(..) | I::Tag(..) | I::Str(..) | I::Arith(_, NK::F, ..)); keep.push(i) }
                }
                self.b[b] = keep
            }
            let c = &mut self.b[pre as usize]; let j = c.pop().unwrap(); c.extend(up); c.push(j)
        }
    }
    fn konst_def(&self, u: V) -> bool { matches!(self.d(u), Some(I::Const(..))) }

    /// Counting that changes nothing. What hangs on a parameter that is only lent to this function lives as long as the
    /// function runs, so nobody has to own it as well.
    fn count(&mut self) {
        self.index(); let n = self.n as usize; let mut root = vec![false; n]; for p in 0..self.params.min(63) { root[p as usize] = self.moved >> p & 1 == 0 }
        let mut fixed = vec![false; n]; // passed on or changed, so its counts matter
        for i in self.b.iter().flatten() { match i { I::Get(..) | I::Tag(..) | I::Len(..) | I::Ptr(..) | I::Ld(..) | I::Cmp(..) | I::Dup(..) | I::Drop(..) | I::CallV(..) => {} I::Call(_, g, a) => for (k, x) in a.iter().enumerate() { if self.w.moved[*g as usize] >> k.min(63) & 1 == 1 { fixed[*x as usize] = true } }, I::Rt(_, f, a, _) if !self.w.keeps[*f as usize] => if self.w.changes[*f as usize] { fixed[a[0] as usize] = true }, i => i.uses(|u| fixed[u as usize] = true) } }
        for p in self.phi.iter().flatten() { for a in &p.a { fixed[*a as usize] = true } }
        // a root may be given another owner, but must not be changed or handed over here
        let mut lost = vec![false; n]; for i in self.b.iter().flatten() { match i { I::Uniq(_, x, _) | I::Out(_, x) => lost[*x as usize] = true, I::Put(x, ..) | I::Push(x, ..) => lost[*x as usize] = true, I::Rt(_, f, a, _) if self.w.changes[*f as usize] => lost[a[0] as usize] = true, I::Call(_, g, a) => for (k, x) in a.iter().enumerate() { if self.w.moved[*g as usize] >> k.min(63) & 1 == 1 { lost[*x as usize] = true } }, _ => {} } }
        for p in self.phi.iter().flatten() { for a in &p.a { lost[*a as usize] = true } }
        for i in 0..n { root[i] &= !lost[i] } let mut lent = root;
        for c in &self.b { for i in c { match i { I::Get(d, x, _) => lent[*d as usize] = lent[*x as usize], I::Ptr(d, x) => lent[*d as usize] = lent[*x as usize], I::Ld(d, p, _, _) => lent[*d as usize] = lent[*p as usize], _ => {} } } }
        for c in &mut self.b { c.retain(|i| !matches!(i, I::Dup(x, _) | I::Drop(x, _) if *x >= self.params && lent[*x as usize] && !fixed[*x as usize])) }
        // one more and at once one less
        for c in &mut self.b { let mut i = 0; while i < c.len() { if let I::Dup(x, _) = c[i] { let mut j = i + 1; while j < c.len() { match &c[j] { I::Drop(y, _) if *y == x => { c.remove(j); c.remove(i); i = i.wrapping_sub(1); break } I::Get(..) | I::Ld(..) | I::Tag(..) | I::Len(..) | I::Ptr(..) | I::Cmp(..) | I::Bits(..) | I::Float(..) | I::Arith(..) | I::Not(..) | I::Neg(..) | I::Conv(..) | I::Str(..) | I::Chk(..) | I::Dup(..) => j += 1, _ => break } } } i = i.wrapping_add(1) } }
    }
    /// Loops that only calculate with decimal numbers in lists, each turn for itself, work on several elements at once.
    fn pack(&mut self) {
        self.index(); let mut plan = vec![]; let nb = self.b.len();
        'loops: for l in &self.s.loops {
            let h = l.head as usize; if self.phi[h].len() != 1 || l.latch.len() != 1 { continue } // the way back may have a block of its own, with nothing in it
            let back = l.latch[0]; let size = l.body.iter().filter(|b| **b).count(); if !(back == l.head && size == 1 || size == 2 && back != l.head && self.phi[back as usize].is_empty() && matches!(self.b[back as usize][..], [I::Jmp(_)])) { continue } let Some(pre) = self.pre(l) else { continue };
            let pk = self.s.preds[h].iter().position(|p| *p == pre).unwrap(); let (i, from, again) = (self.phi[h][0].d, self.phi[h][0].a[pk], self.phi[h][0].a[1 - pk]);
            if matches!(self.d(from), Some(I::Pack(_))) { continue } // done when it still was in a function of its own
            let here: HashSet<V> = self.b[h].iter().filter_map(|x| x.def()).collect(); let fixed = |v: V| v != i && !here.contains(&v);
            let mut p = Pack { d: 0, from, to: 0, args: vec![], inside: vec![], apart: vec![], steps: vec![] }; let mut place: HashMap<V, Option<u8>> = HashMap::from([(i, None)]); let mut val: HashMap<V, u8> = HashMap::new(); let (mut lists, mut wrote): (Vec<(u8, Option<u8>)>, Vec<(u8, Option<u8>)>) = (vec![], vec![]);
            fn arg(p: &mut Pack, v: V) -> u8 { p.args.iter().position(|x| *x == v).unwrap_or_else(|| { p.args.push(v); p.args.len() - 1 }) as u8 }
            let (mut step, mut cmp) = (None, None);
            for x in &self.b[h] {
                if p.steps.len() > 14 || p.args.len() > 12 { continue 'loops }
                let get = |p: &mut Pack, val: &HashMap<V, u8>, v: V| if let Some(t) = val.get(&v) { Some(PV::T(*t)) } else if fixed(v) { Some(PV::A(arg(p, v))) } else { None };
                match x {
                    I::Poll => {} I::Bits(BO::Step, IK::I64, d, a, one) if *a == i && self.k(*one) == Some(1) && step.is_none() => step = Some(*d),
                    I::Arith(Op::Add, NK::I(IK::I64), d, a, b, _) if *a == i && fixed(*b) => { let k = arg(&mut p, *b); place.insert(*d, Some(k)); } I::Arith(Op::Add, NK::I(IK::I64), d, b, a, _) if *a == i && fixed(*b) => { let k = arg(&mut p, *b); place.insert(*d, Some(k)); }
                    I::Chk(a, n, _) if fixed(*n) => { let Some(q) = place.get(a) else { continue 'loops }; let k = arg(&mut p, *n); p.inside.push((*q, k)) }
                    I::Ld(d, q, a, 0) if fixed(*q) => { let Some(at) = place.get(a) else { continue 'loops }; let k = arg(&mut p, *q); val.insert(*d, p.steps.len() as u8); lists.push((k, *at)); p.steps.push(PS::Load(k, *at)) }
                    I::St(q, a, v, 0) if fixed(*q) => { let Some(at) = place.get(a) else { continue 'loops }; let Some(v) = get(&mut p, &val, *v) else { continue 'loops }; let k = arg(&mut p, *q); wrote.push((k, *at)); p.steps.push(PS::Store(k, *at, v)) }
                    I::Arith(op, NK::F, d, a, b, _) if *op != Op::Rem => { let (Some(a), Some(b)) = (get(&mut p, &val, *a), get(&mut p, &val, *b)) else { continue 'loops }; val.insert(*d, p.steps.len() as u8); p.steps.push(PS::Op(*op, a, b)) }
                    I::Float(FO::Sqrt, d, a) => { let Some(a) = get(&mut p, &val, *a) else { continue 'loops }; val.insert(*d, p.steps.len() as u8); p.steps.push(PS::Sqrt(a)) }
                    I::Cmp(Op::Lt, NK::I(IK::I64), d, a, n) if Some(*a) == step && fixed(*n) => { p.to = *n; cmp = Some(*d) } I::Br(c, y, _) if Some(*c) == cmp && *y == back => {} _ => continue 'loops,
                }
            }
            if step != Some(again) || cmp.is_none() || wrote.is_empty() { continue }
            // nothing but the counter is needed after the loop
            let own: HashSet<V> = here.iter().copied().filter(|v| Some(*v) != step && Some(*v) != cmp).collect(); if (0..nb).filter(|b| *b != h).any(|b| { let mut u = false; for x in &self.b[b] { x.uses(|v| u |= own.contains(&v)) } u || self.phi[b].iter().any(|p| p.a.iter().any(|a| own.contains(a))) }) { continue }
            // a list that is written may only be used at the very same places
            for (w, at) in &wrote { for (q, b) in lists.iter().chain(&wrote) { if q == w { if at != b { continue 'loops } } else if !p.apart.contains(&(*w, *q)) { p.apart.push((*w, *q)) } } }
            let mut spots = lists.clone(); spots.extend(&wrote); spots.sort_unstable(); spots.dedup(); if spots.len() > 6 { continue } plan.push((h, pk, pre, p))
        }
        for (h, pk, pre, mut p) in plan { p.d = self.n; self.n += 1; self.phi[h][0].a[pk] = p.d; let c = &mut self.b[pre as usize]; let at = c.len() - 1; c.insert(at, I::Pack(Box::new(p))) }
    }
    /// Leaves out what nobody asks for.
    fn sweep(&mut self) {
        let n = self.n as usize; let mut need = vec![false; n]; let mut st: Vec<V> = vec![]; self.index(); let of: HashMap<V, (usize, usize)> = self.phi.iter().enumerate().flat_map(|(b, p)| p.iter().enumerate().map(move |(k, p)| (p.d, (b, k)))).collect();
        for i in self.b.iter().flatten() { if !idle(i) { i.uses(|u| st.push(u)) } }
        while let Some(v) = st.pop() { if std::mem::replace(&mut need[v as usize], true) { continue } if let Some((b, k)) = of.get(&v) { st.extend(&self.phi[*b][*k].a) } else if let Some(i) = self.d(v) { if idle(i) { i.uses(|u| st.push(u)) } } }
        for c in &mut self.b { c.retain(|i| !idle(i) || need[i.def().unwrap() as usize]) } for p in &mut self.phi { p.retain(|p| need[p.d as usize]) } self.konst.retain(|_, r| need[*r as usize])
    }

    /// Objects that never leave the function need no memory: their fields become registers. Every owner of such an object
    /// then owns one share of each field, so counting the object becomes counting the fields.
    fn scalars(&self) -> HashMap<V, (V, u64)> {
        let mut o = HashMap::new(); if without("scalar") { return o } let n = self.n as usize; let mut up: Vec<V> = (0..self.n).collect(); fn top(up: &mut [V], mut v: V) -> V { while up[v as usize] != v { up[v as usize] = up[up[v as usize] as usize]; v = up[v as usize] } v }
        let join = |up: &mut Vec<V>, a, b| { let (a, b) = (top(up, a), top(up, b)); up[a as usize] = b };
        for p in self.phi.iter().flatten() { for a in &p.a { if self.k(*a).is_none_or(|k| k & 1 == 0) { join(&mut up, p.d, *a) } } } for i in self.b.iter().flatten() { if let I::Uniq(d, x, _) = i { join(&mut up, *d, *x) } }
        let mut bad = vec![false; n]; let mut info: HashMap<V, (usize, u64, u64)> = HashMap::new(); // fields, objects, numbers
        for v in 0..self.params { let t = top(&mut up, v); bad[t as usize] = true } for (k, r) in &self.konst { if k & 1 == 0 { let t = top(&mut up, *r); bad[t as usize] = true } }
        for i in self.b.iter().flatten() { match i {
            I::New(d, _, m, a) => { let t = top(&mut up, *d); let x = info.entry(t).or_default(); x.0 = x.0.max(a.len()); x.1 |= m; x.2 |= !m & ((1u64 << a.len().min(63)) - 1); if a.len() > 16 { bad[t as usize] = true } for u in a { let t = top(&mut up, *u); bad[t as usize] = true } }
            I::Get(d, ..) | I::Tag(d, _) => { let t = top(&mut up, *d); bad[t as usize] = true }
            I::Dup(..) | I::Drop(..) | I::Uniq(..) => {} I::Put(_, _, v) => { let t = top(&mut up, *v); bad[t as usize] = true }
            i => { let mut v = vec![]; i.uses(|u| v.push(u)); v.extend(i.def()); for u in v { let t = top(&mut up, u); bad[t as usize] = true } }
        } }
        for v in 0..self.n { let t = top(&mut up, v); if !bad[t as usize] { if let Some(x) = info.get(&t) { if x.1 & x.2 == 0 { o.insert(v, (x.0 as V, x.1)); } } } } o
    }
    /// Back to ordinary registers: the values that meet in a block are moved on every way to it.
    fn out(mut self, f: &mut IFn) {
        self.index(); let sc = self.scalars(); let mut regs = self.n; let mut at: HashMap<V, V> = HashMap::new(); // first register of the tag and the fields
        let mut vs: Vec<V> = sc.keys().copied().collect(); vs.sort_unstable(); for v in vs { at.insert(v, regs); regs += 1 + sc[&v].0 }
        let nb = self.b.len(); let konst: HashMap<V, i64> = self.konst.iter().map(|(k, r)| (*r, *k)).collect(); let mut b: Blocks = vec![];
        for c in std::mem::take(&mut self.b) {
            let mut o = Vec::with_capacity(c.len());
            for i in c { match &i {
                I::New(d, t, _, a) if at.contains_key(d) => { let r = at[d]; o.push(I::Const(r, *t as i64)); for k in 0..sc[d].0 { o.push(match a.get(k as usize) { Some(x) => I::Mov(r + 1 + k, *x), None => I::Const(r + 1 + k, 0) }) } }
                I::Get(d, x, k) if at.contains_key(x) => o.push(I::Mov(*d, at[x] + 1 + k)), I::Tag(d, x) if at.contains_key(x) => o.push(I::Mov(*d, at[x])), I::Put(x, k, v) if at.contains_key(x) => o.push(I::Mov(at[x] + 1 + k, *v)),
                I::Uniq(d, x, _) if at.contains_key(d) => for k in 0..=sc[d].0 { o.push(I::Mov(at[d] + k, at[x] + k)) },
                I::Dup(x, _) | I::Drop(x, _) if at.contains_key(x) => for k in 0..sc[x].0 { if sc[x].1 >> k & 1 == 1 { let r = at[x] + 1 + k; o.push(if matches!(i, I::Dup(..)) { I::Dup(r, false) } else { I::Drop(r, false) }) } },
                I::Br(c, y, n) if konst.contains_key(c) => o.push(I::Jmp(if konst[c] != 0 { *y } else { *n })),
                I::Switch(c, lo, to, no) if konst.contains_key(c) => o.push(I::Jmp(konst[c].checked_sub(*lo).and_then(|i| to.get(usize::try_from(i).ok()?)).copied().unwrap_or(*no))),
                _ => o.push(i),
            } }
            b.push(o)
        }
        for t in 0..nb { if self.phi[t].is_empty() { continue } for (k, p) in self.s.preds[t].iter().enumerate() {
            let mut mv: Vec<(V, V)> = vec![]; for x in &self.phi[t] { let a = x.a[k]; if let Some(r) = at.get(&x.d) { for j in 0..=sc[&x.d].0 { mv.push((r + j, match at.get(&a) { Some(s) => s + j, None => { let c = konst[&a]; let r = regs; regs += 1; b[*p as usize].insert(0, I::Const(r, if j == 0 { c >> 1 } else { 0 })); r } })) } } else { mv.push((x.d, a)) } }
            let mv = moves(mv, &mut regs); if mv.is_empty() { continue }
            let c = &mut b[*p as usize]; if matches!(c.last(), Some(I::Jmp(_))) { let j = c.pop().unwrap(); if j.next()[0] as usize == t { c.extend(mv) } c.push(j) } else { let n = b.len() as u32; let mut c = mv; c.push(I::Jmp(t as u32)); b.push(c); b[*p as usize].last_mut().unwrap().retarget(|x| if *x == t as u32 { *x = n }) }
        } }
        let mut ks: Vec<_> = konst.into_iter().collect(); ks.sort_unstable(); let mut e: Vec<I> = ks.into_iter().map(|(r, k)| I::Const(r, k)).collect(); e.append(&mut b[0]); b[0] = e;
        // small numbers again
        let mut new: HashMap<V, V> = (0..self.params).map(|p| (p, p)).collect(); let mut r = self.params; for i in b.iter_mut().flatten() { let mut g = |v: &mut V| *v = *new.entry(*v).or_insert_with(|| { r += 1; r - 1 }); let h: *mut _ = &mut g; i.change(|u| unsafe { (*h)(u) }, |d| unsafe { (*h)(d) }) }
        f.blocks = b; f.regs = r
    }
}
/// Moves that happen at the same moment, one after the other.
pub fn moves(mut mv: Vec<(V, V)>, regs: &mut V) -> Vec<I> {
    mv.retain(|m| m.0 != m.1); let mut o = vec![];
    while !mv.is_empty() { if let Some(i) = mv.iter().position(|m| !mv.iter().any(|x| x.1 == m.0)) { let (d, s) = mv.swap_remove(i); o.push(I::Mov(d, s)) } else { let s = mv[0].1; let t = *regs; *regs += 1; o.push(I::Mov(t, s)); for m in &mut mv { if m.1 == s { m.1 = t } } } } o
}
/// The order of `tidy`, without joining blocks.
fn order(b: &mut Blocks) { let mut o = vec![]; let mut state = vec![false; b.len()]; let mut st = vec![(0u32, false)]; while let Some((x, done)) = st.pop() { if done { o.push(x); continue } if std::mem::replace(&mut state[x as usize], true) { continue } st.push((x, true)); for t in next(&b[x as usize]) { if !state[t as usize] { st.push((t, false)) } } } o.reverse(); let mut new = vec![NO; b.len()]; for (i, x) in o.iter().enumerate() { new[*x as usize] = i as u32 } *b = o.iter().map(|x| { let mut c = std::mem::take(&mut b[*x as usize]); if let Some(l) = c.last_mut() { l.retarget(|t| *t = new[*t as usize]) } c }).collect() }
fn number(all: &mut HashMap<i64, V>, n: &mut V, v: i64) -> V { *all.entry(v).or_insert_with(|| { *n += 1; *n - 1 }) }
fn nk_code(k: NK) -> u64 { match k { NK::F => 8, NK::I(k) => k as u64 } }
/// Changing the kind of number keeps the value and cannot fail.
fn fits(a: NK, t: NK) -> bool { match (a, t) { (NK::F, NK::F) => true, (NK::I(a), NK::I(t)) => a.range().0 >= t.range().0 && a.range().1 <= t.range().1, _ => false } }
fn negate(o: Op) -> Op { match o { Op::Eq => Op::Ne, Op::Ne => Op::Eq, Op::Lt => Op::Ge, Op::Ge => Op::Lt, Op::Gt => Op::Le, _ => Op::Gt } }
/// One key for `a < b` and `b > a`.
fn cmp_key(o: Op, k: NK, a: V, b: V) -> Key { let (o, a, b) = match o { Op::Gt => (Op::Lt, b, a), Op::Ge => (Op::Le, b, a), Op::Eq | Op::Ne if a > b => (o, b, a), o => (o, a, b) }; (3, (o as u64) << 8 | nk_code(k), a as u64, b as u64) }
/// Has no effect besides its result.
fn idle(i: &I) -> bool { match i { I::Const(..) | I::Str(..) | I::Mov(..) | I::Cmp(..) | I::Neg(NK::F, ..) | I::Not(..) | I::Get(..) | I::Tag(..) | I::Len(..) | I::Ptr(..) | I::Ld(..) | I::Bits(..) | I::Float(..) => true, I::Arith(o, NK::F, ..) => *o != Op::Rem, I::Conv(a, t, ..) => fits(*a, *t) || *t == NK::F, _ => false } }

#[cfg(test)] mod tests {
    use super::*;
    /// The optimizer must know every built-in function that changes something in place, or it would trust old values.
    #[test] fn the_list_of_changing_functions_is_complete() {
        let mut n = 0; for (_, src) in crate::run::LIBS { for l in src.lines() { let Some(r) = l.strip_prefix("extern fn ") else { continue }; let name = &r[..r.find(['<', '(']).unwrap()]; let head = &r[r.find('(').unwrap()..]; if head.contains("mut ") { assert!(CHANGES.contains(&name), "{name} takes something `mut`"); n += 1 } } } assert_eq!(n + 5, CHANGES.len(), "the five of their own: %map_set, %map_raw, %fill, %map_add, %map_add_join");
        // a page must know every name, or the compiler inside it stops
        let page = include_str!("web.rs"); let far = [crate::svc::TABLE, crate::net::TABLE, crate::live::TABLE, crate::task::TABLE, crate::os::TABLE, crate::page::TABLE].concat(); for t in far { assert!(rt::AWAY.contains(&t.0) || page.contains(&format!("(\"{}\",", t.0)), "{} is missing in rt::AWAY", t.0) }
        for l in [CHANGES, KEEPS, CALM, READS, FRESH] { for x in l { /* `Push` is an instruction of its own */ assert!(*x == "List.push" || rt::TABLE.iter().any(|t| t.0 == *x), "there is no {x}"); assert!(CHANGES.contains(x) as u8 + READS.contains(x) as u8 <= 1) } }
    }
    #[test] fn dividing_by_a_known_number() { // every way of the code generator against the plain division
        let mut src = String::from("fn id(x: i64) -> i64 { x }\nfn idu(x: u64) -> u64 { x }\n"); let ks = [2i64, 3, 5, 7, 10, 60, 64, 125, 641, 1000, 4096, 86400, 1000003, 6700417, i64::MAX, 1 << 62, (1 << 40) + 1]; let xs = [0, 1, -1, 2, -2, 9, -9, 999, 1000, -1000, i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1, 1 << 40, -(1 << 40), 123456789012345678];
        src += "test \"d\" {\n"; for k in ks { for x in xs { let y = if x == i64::MIN { "(-9223372036854775807 - 1)".to_string() } else { format!("({x})") }; src += &format!("assert id({y}) / {k} == {} && id({y}) % {k} == {}\n", if x / k == i64::MIN { unreachable!() } else { x / k }, x % k); if x >= 0 { src += &format!("assert idu({x}) / {k} == {} && idu({x}) % {k} == {}\n", x / k, x % k) } } } src += "}\n";
        let p = crate::run::compile(vec![("t".into(), src)]).unwrap_or_else(|(f, e)| panic!("{}", f.show(&e[0]))); let l = crate::run::Loaded::new(p, crate::run::Engine::Jit).unwrap(); let r = crate::run::tests(&l, None, 1, 0, false); assert!(l.code.is_some() && r[0].ok, "{}", r[0].msg)
    }
}
