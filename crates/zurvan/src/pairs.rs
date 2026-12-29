//! Two decimal numbers at once: `v.x` and `v.y` stand next to each other in memory, and what is done with the one is mostly
//! done with the other too. This looks for two neighbouring fields that are written, and goes back to where the numbers
//! come from as long as both ways are the same.
use crate::{ast::Op, ir::*, opt::without};
use std::collections::HashMap;

/// The function with pairs, and which registers hold them; nothing when there is nothing to win.
pub fn pairs(f: &IFn) -> Option<(IFn, Vec<bool>)> {
    if without("pairs") || !f.blocks.iter().any(|c| c.iter().filter(|i| matches!(i, I::Put(..))).count() > 1 && c.iter().any(|i| matches!(i, I::Arith(_, NK::F, ..)))) { return None }
    let mut sets = vec![0u32; f.regs as usize]; for p in 0..f.params as usize { sets[p] = 2 } for d in f.blocks.iter().flatten().filter_map(|i| i.def()) { sets[d as usize] += 1 }
    let mut o = f.clone(); let mut wide = vec![false; f.regs as usize]; let mut any = false;
    for b in 0..o.blocks.len() { let (mut regs, w) = (o.regs, wide.clone()); if let Some(c) = block(&o, b, &sets, &mut regs, &mut wide) { o.blocks[b] = c; o.regs = regs; sets.resize(regs as usize, 1); any = true } else { wide = w } }
    any.then(|| { wide.resize(o.regs as usize, false); (o, wide) })
}
struct Work<'a> { c: &'a [I], at: HashMap<V, usize>, sets: &'a [u32], have: HashMap<(V, V), V>, both: HashMap<V, V>, add: Vec<(usize, I)>, /** reads of two fields, and writes that wait for their neighbour */ reads: Vec<(usize, u32)>, moved: Vec<(usize, usize, u32)>, regs: &'a mut u32, wide: &'a mut Vec<bool> }
/// Instructions that a read or a write of a field may pass.
fn calm(i: &I) -> bool { matches!(i, I::Const(..) | I::Mov(..) | I::Arith(..) | I::Float(..) | I::Get(..) | I::Put(..) | I::Ld(..) | I::Chk(..) | I::Bits(..) | I::Cmp(..) | I::Own(..) | I::Len(..) | I::Ptr(..) | I::Neg(..) | I::Conv(..)) }
impl Work<'_> {
    fn new_reg(&mut self) -> V { *self.regs += 1; self.wide.resize(*self.regs as usize, false); self.wide[*self.regs as usize - 1] = true; *self.regs - 1 }
    /// The register that holds `a` below and `b` above, if it can be made; `deep` keeps this from going on for ever.
    fn pack(&mut self, a: V, b: V, deep: u32) -> Option<V> {
        if let Some(v) = self.have.get(&(a, b)) { return Some(*v) } if deep == 0 { return None }
        if a == b { if let Some(v) = self.both.get(&a) { return Some(*v) } if self.sets[a as usize] != 1 { return None } let v = self.new_reg(); let at = self.at.get(&a).map_or(0, |k| k + 1); self.add.push((at, I::Both(v, a))); self.both.insert(a, v); return Some(v) }
        let (i, j) = (*self.at.get(&a)?, *self.at.get(&b)?); let (n, m) = (self.add.len(), *self.regs);
        let r = match (&self.c[i], &self.c[j]) {
            (I::Arith(o, NK::F, _, x, y, _), I::Arith(p, NK::F, _, z, w, _)) if o == p && *o != Op::Rem => {
                let (o, x, y, z, w) = (*o, *x, *y, *z, *w); let turned = matches!(o, Op::Add | Op::Mul); let mut r = self.pack(x, z, deep - 1).and_then(|l| Some((l, self.pack(y, w, deep - 1)?)));
                if r.is_none() && turned { self.undo(n, m); r = self.pack(x, w, deep - 1).and_then(|l| Some((l, self.pack(y, z, deep - 1)?))) } let (l, h) = r?; let v = self.new_reg(); self.add.push((i.max(j) + 1, I::Arith2(o, v, l, h))); Some(v) }
            (I::Get(_, x, p), I::Get(_, y, q)) if x == y && *q == *p + 1 => {
                // read where the first of the two was read, if nobody writes the other one on the way
                let late = if i < j { *q } else { *p }; let (s, e) = (i.min(j), i.max(j)); if !self.c[s..e].iter().all(|k| calm(k) && !matches!(k, I::Put(_, g, _) if *g == late) && k.def() != Some(*x)) || self.moved.iter().any(|m| m.0 < s && s < m.1 && (m.2 == *p || m.2 == *q)) { return None }
                let (x, p) = (*x, *p); self.reads.push((s, p)); let v = self.new_reg(); self.add.push((s + 1, I::Get2(v, x, p))); Some(v) }
            _ => None,
        };
        if let Some(v) = r { self.have.insert((a, b), v); } else { self.undo(n, m) } r
    }
    fn undo(&mut self, n: usize, m: u32) { self.add.truncate(n); *self.regs = m; self.wide.truncate(m as usize); self.have.retain(|_, v| *v < m); self.both.retain(|_, v| *v < m) }
}
fn cost(c: &[I]) -> u32 { c.iter().map(|i| match i { I::Get(..) | I::Both(..) => 1, I::Sum2(..) => 2, _ => 2 }).sum() }
fn block(f: &IFn, b: usize, sets: &[u32], regs: &mut u32, wide: &mut Vec<bool>) -> Option<Vec<I>> {
    let c = &f.blocks[b][..]; if c.len() > 400 { return None }
    let mut at = HashMap::new(); for (k, i) in c.iter().enumerate() { if let Some(d) = i.def() { if sets[d as usize] == 1 { at.insert(d, k); } } }
    let mut w = Work { c, at, sets, have: HashMap::new(), both: HashMap::new(), add: vec![], reads: vec![], moved: vec![], regs, wide }; let mut gone = vec![false; c.len()];
    // two neighbouring fields of one object that are written
    for i in 0..c.len() { let I::Put(x, p, a) = c[i] else { continue }; if gone[i] { continue }
        for j in i + 1..c.len().min(i + 40) { match c[j] {
            I::Put(y, q, d) if y == x && (q == p + 1 || q + 1 == p) && !gone[j] => {
                let (lo, a, d) = if q > p { (p, a, d) } else { (q, d, a) }; let (n, m) = (w.add.len(), *w.regs);
                if let Some(v) = w.pack(a, d, 12) { if w.reads.iter().any(|r| i < r.0 && r.0 < j && (r.1 == p || r.1 + 1 == p)) { w.undo(n, m) } else { gone[i] = true; gone[j] = true; w.moved.push((i, j, p)); w.add.push((j + 1, I::Put2(x, lo, v))) } } break }
            // the first number is written later now, so nobody may look at that field before
            ref k => if !calm(k) || field(k) == Some(p) || k.def() == Some(x) { break }
        } } }
    if !gone.contains(&true) { return None }
    // the sum of two products whose factors are pairs already
    let mut sums: Vec<(usize, V)> = vec![]; for k in 0..c.len() { let I::Arith(Op::Add, NK::F, _, a, d, _) = c[k] else { continue }; let (Some(i), Some(j)) = (w.at.get(&a), w.at.get(&d)) else { continue };
        if let (I::Arith(Op::Mul, _, _, x, y, _), I::Arith(Op::Mul, _, _, z, u, _)) = (&c[*i], &c[*j]) { if a != d && w.have.contains_key(&(*x, *z)) && w.have.contains_key(&(*y, *u)) { if let Some(v) = w.pack(a, d, 2) { sums.push((k, v)) } } } }
    let mut add = std::mem::take(&mut w.add); add.sort_by_key(|x| x.0); let mut add = add.into_iter().peekable(); let mut o = Vec::with_capacity(c.len());
    for k in 0..=c.len() { while add.peek().is_some_and(|x| x.0 == k) { o.push(add.next().unwrap().1) } if k == c.len() || gone[k] { continue } if let Some((_, v)) = sums.iter().find(|s| s.0 == k) { o.push(I::Sum2(c[k].def().unwrap(), *v)) } else { o.push(c[k].clone()) } }
    // what nobody needs any more
    loop {
        let mut uses: HashMap<V, u32> = HashMap::new(); for (k, c) in f.blocks.iter().enumerate() { for i in if k == b { &o } else { c } { i.uses(|u| *uses.entry(u).or_default() += 1) } }
        let n = o.len(); o.retain(|i| !matches!(i, I::Arith(_, NK::F, d, ..) | I::Arith2(_, d, ..) | I::Get(d, ..) | I::Get2(d, ..) | I::Both(d, _) | I::Float(_, d, _) if !uses.contains_key(d)) || matches!(i, I::Arith(Op::Rem, ..))); if o.len() == n { break }
    }
    (cost(&o) < cost(c)).then_some(o)
}
/// The field that an instruction reads or writes.
fn field(i: &I) -> Option<u32> { match i { I::Get(_, _, f) | I::Put(_, f, _) => Some(*f), _ => None } }
