//! Two decimal numbers at once: `v.x` and `v.y` stand next to each other in memory, and what is done with the one is mostly
//! done with the other too. This looks for two neighbouring fields that are written, and goes back to where the numbers
//! come from as long as both ways are the same.
use crate::{ast::Op, ir::*, opt::{live_in, without}};
use std::collections::{HashMap, HashSet};

/// The function with pairs, and which registers hold them; nothing when there is nothing to win.
pub fn pairs(f: &IFn) -> Option<(IFn, Vec<bool>)> {
    let slow = |c: &Vec<I>| c.iter().filter(|i| dear(i)).count() > 1; if without("pairs") || !f.blocks.iter().any(|c| c.iter().filter(|i| matches!(i, I::Put(..))).count() > 1 && c.iter().any(|i| matches!(i, I::Arith(_, NK::F, ..))) || slow(c)) { return None }
    let mut sets = vec![0u32; f.regs as usize]; for p in 0..f.params as usize { sets[p] = 2 } for d in f.blocks.iter().flatten().filter_map(|i| i.def()) { sets[d as usize] += 1 }
    let mut o = f.clone(); let mut wide = vec![false; f.regs as usize]; let mut any = false;
    for b in 0..o.blocks.len() { let (mut regs, w) = (o.regs, wide.clone()); if let Some(c) = block(&o, b, &sets, &mut regs, &mut wide) { o.blocks = c; o.regs = regs; sets.resize(regs as usize, 1); any = true } else { wide = w }
        if slow(&o.blocks[b]) { let mut regs = o.regs; wide.resize(regs as usize, false); if let Some(c) = twins(&o.blocks[b], &sets, &mut regs, &mut wide) { o.blocks[b] = c; o.regs = regs; sets.resize(regs as usize, 1); any = true } } }
    // one number of a pair twice: straight from the pair
    if any { let mut half: HashMap<V, (V, bool)> = HashMap::new(); for i in o.blocks.iter().flatten() { if let I::Half(d, v, up) = i { half.insert(*d, (*v, *up)); } }
        for c in &mut o.blocks { let here: HashSet<V> = c.iter().filter_map(|i| i.def()).collect(); for i in c.iter_mut() { if let I::Both(d, x) = i { if let Some((v, up)) = half.get(x) { if here.contains(x) && sets.get(*x as usize) == Some(&1) { *i = if *up { I::Upper2(*d, *v) } else { I::Both(*d, *v) } } } } } } }
    // halves that nobody asks for
    while any { let mut uses: HashSet<V> = HashSet::new(); for i in o.blocks.iter().flatten() { i.uses(|u| { uses.insert(u); }) } let mut n = 0; for c in &mut o.blocks { n += c.len(); c.retain(|i| !matches!(i, I::Half(d, ..) | I::Both(d, _) | I::Join(d, ..) | I::Arith2(_, d, ..) | I::Sqrt2(d, _) | I::Get2(d, ..) | I::Load2(d, ..) | I::Sums(d, ..) | I::Upper2(d, _) if !uses.contains(d))); n -= c.len() } if n == 0 { break } }
    any.then(|| { wide.resize(o.regs as usize, false); (o, wide) })
}
struct Work<'a> { f: &'a IFn, b: usize, at: HashMap<V, (usize, usize)>, sets: &'a [u32], have: HashMap<(V, V), V>, /** tried already */ no: HashSet<(V, V)>, both: HashMap<V, V>, /** block, place and what comes there */ add: Vec<(usize, usize, I)>, /** reads of two fields, and writes that wait for their neighbour */ reads: Vec<(usize, u32)>, moved: Vec<(usize, usize, u32)>, regs: &'a mut u32, wide: &'a mut Vec<bool> }
/// Instructions that a read or a write of a field may pass.
fn calm(i: &I) -> bool { matches!(i, I::Const(..) | I::Mov(..) | I::Arith(..) | I::Float(..) | I::Get(..) | I::Put(..) | I::Ld(..) | I::Chk(..) | I::Bits(..) | I::Cmp(..) | I::Own(..) | I::Len(..) | I::Ptr(..) | I::Neg(..) | I::Conv(..)) }
impl Work<'_> {
    fn new_reg(&mut self) -> V { *self.regs += 1; self.wide.resize(*self.regs as usize, false); self.wide[*self.regs as usize - 1] = true; *self.regs - 1 }
    /// The register that holds `a` below and `b` above, if it can be made; `deep` keeps this from going on for ever.
    fn pack(&mut self, a: V, b: V, deep: u32) -> Option<V> {
        if let Some(v) = self.have.get(&(a, b)) { return Some(*v) } if deep == 0 || self.no.contains(&(a, b)) { return None }
        if a == b { if let Some(v) = self.both.get(&a) { return Some(*v) } if self.sets[a as usize] != 1 { return None } let v = self.new_reg(); let at = self.at.get(&a).map_or((self.b, 0), |k| (k.0, k.1 + 1)); self.add.push((at.0, at.1, I::Both(v, a))); self.both.insert(a, v); return Some(v) }
        let ((q, i), (t, j)) = (*self.at.get(&a)?, *self.at.get(&b)?); if q != t { return None } // the same block, often one before the loop
        let (n, m) = (self.add.len(), *self.regs);
        let mut r = None; if self.go((q, i), (t, j), deep).is_some_and(|v| { r = Some(v); true }) { self.have.insert((a, b), r.unwrap()); } else { self.no.insert((a, b)); self.undo(n, m) } r
    }
    fn go(&mut self, (q, i): (usize, usize), (_, j): (usize, usize), deep: u32) -> Option<V> {
        let c = &self.f.blocks[q][..]; let (n, m) = (self.add.len(), *self.regs);
        match (&c[i], &c[j]) {
            (I::Arith(o, NK::F, _, x, y, _), I::Arith(p, NK::F, _, z, w, _)) if o == p && *o != Op::Rem => {
                let (o, x, y, z, w) = (*o, *x, *y, *z, *w); let turned = matches!(o, Op::Add | Op::Mul); let mut r = self.pack(x, z, deep - 1).and_then(|l| Some((l, self.pack(y, w, deep - 1)?)));
                if r.is_none() && turned { self.undo(n, m); r = self.pack(x, w, deep - 1).and_then(|l| Some((l, self.pack(y, z, deep - 1)?))) } let (l, h) = r?; let v = self.new_reg(); self.add.push((q, i.max(j) + 1, I::Arith2(o, v, l, h))); Some(v) }
            (I::Get(_, x, p), I::Get(_, y, n)) if *n == *p + 1 && self.root(*x) == self.root(*y) => {
                let x = if i < j { x } else { y };
                // read where the first of the two was read, if nobody writes the other one on the way
                let late = if i < j { *n } else { *p }; let (s, e) = (i.min(j), i.max(j)); if !c[s..e].iter().all(|k| calm(k) && !matches!(k, I::Put(_, g, _) if *g == late) && k.def() != Some(*x)) || q == self.b && self.moved.iter().any(|m| m.0 < s && s < m.1 && (m.2 == *p || m.2 == *n)) { return None }
                let (x, p) = (*x, *p); if q == self.b { self.reads.push((s, p)) } let v = self.new_reg(); self.add.push((q, s + 1, I::Get2(v, x, p))); Some(v) }
            _ => None,
        }
    }
    /// The object before it was made unshared: the same fields, until one of them is written.
    fn root(&self, mut v: V) -> V { while let Some((q, k)) = self.at.get(&v) { match self.f.blocks[*q][*k] { I::Own(_, x, ..) | I::Uniq(_, x, _) => v = x, _ => break } } v }
    fn undo(&mut self, n: usize, m: u32) { self.add.truncate(n); *self.regs = m; self.wide.truncate(m as usize); self.have.retain(|_, v| *v < m); self.both.retain(|_, v| *v < m) }
}
/// Reading is half as dear as the rest, because it is often a part of another instruction.
fn cost(c: &[I]) -> u32 { c.iter().map(|i| match i { I::Get(..) => 1, _ => 2 }).sum() }
fn block(f: &IFn, b: usize, sets: &[u32], regs: &mut u32, wide: &mut Vec<bool>) -> Option<Vec<Vec<I>>> {
    let c = &f.blocks[b][..]; if c.len() > 2500 { return None }
    let mut at = HashMap::new(); for (q, c) in f.blocks.iter().enumerate() { for (k, i) in c.iter().enumerate() { if let Some(d) = i.def() { if sets[d as usize] == 1 { at.insert(d, (q, k)); } } } }
    let mut w = Work { f, b, at, sets, have: HashMap::new(), no: HashSet::new(), both: HashMap::new(), add: vec![], reads: vec![], moved: vec![], regs, wide }; let mut gone = vec![false; c.len()]; let mut left = gone.clone();
    // two neighbouring fields of one object that are written
    for i in 0..c.len() { let I::Put(x, p, a) = c[i] else { continue }; if gone[i] || left[i] { continue }
        for j in i + 1..c.len().min(i + 40) { match c[j] {
            I::Put(y, q, d) if y == x && (q == p + 1 || q + 1 == p) && !gone[j] => {
                let (lo, a, d) = if q > p { (p, a, d) } else { (q, d, a) }; let (n, m) = (w.add.len(), *w.regs); left[j] = true; // or the next pair would stand across this one, and reading it back waits for both
                if let Some(v) = w.pack(a, d, 64) { if w.reads.iter().any(|r| i < r.0 && r.0 < j && (r.1 == p || r.1 + 1 == p)) { w.undo(n, m) } else { gone[i] = true; gone[j] = true; w.moved.push((i, j, p)); w.add.push((b, j + 1, I::Put2(x, lo, v))) } } break }
            // the first number is written later now, so nobody may look at that field before
            ref k => if !calm(k) || field(k) == Some(p) || k.def() == Some(x) { break }
        } } }
    if !gone.contains(&true) { return None }
    // the sum of two products whose factors are pairs already
    let mut sums: Vec<(usize, V)> = vec![]; for k in 0..c.len() { let I::Arith(Op::Add, NK::F, _, a, d, _) = c[k] else { continue }; let (Some(i), Some(j)) = (w.at.get(&a), w.at.get(&d)) else { continue };
        if let (I::Arith(Op::Mul, _, _, x, y, _), I::Arith(Op::Mul, _, _, z, u, _)) = (&f.blocks[i.0][i.1], &f.blocks[j.0][j.1]) { if a != d && i.0 == b && j.0 == b && w.have.contains_key(&(*x, *z)) && w.have.contains_key(&(*y, *u)) { if let Some(v) = w.pack(a, d, 2) { sums.push((k, v)) } } } }
    let mut add = std::mem::take(&mut w.add); add.sort_by_key(|x| (x.0, x.1)); let mut add = add.into_iter().peekable(); let mut all = f.blocks.clone();
    while let Some(q) = add.peek().map(|x| x.0) {
        let c = &f.blocks[q]; let mut o = Vec::with_capacity(c.len() + 8);
        for k in 0..=c.len() { while add.peek().is_some_and(|x| x.0 == q && x.1 == k) { o.push(add.next().unwrap().2) } if k == c.len() || q == b && gone[k] { continue } if let Some((_, v)) = sums.iter().find(|s| q == b && s.0 == k) { o.push(I::Sum2(c[k].def().unwrap(), *v)) } else { o.push(c[k].clone()) } } all[q] = o
    }
    // a number that is only needed after this block is taken out of its pair there
    let mut out: HashMap<V, (V, bool)> = HashMap::new(); for ((x, y), v) in &w.have { for (s, up) in [(x, false), (y, true)] { if w.at.get(s).is_some_and(|k| k.0 == b) { out.entry(*s).or_insert((*v, up)); } } }
    // what nobody needs any more
    loop {
        let mut uses: HashSet<V> = HashSet::new(); for (q, o) in all.iter().enumerate() { for i in o { i.uses(|u| if q == b || !out.contains_key(&u) { uses.insert(u); }) } } let mut n = 0;
        for o in &mut all { n += o.len(); o.retain(|i| !matches!(i, I::Arith(_, NK::F, d, ..) | I::Arith2(_, d, ..) | I::Get(d, ..) | I::Get2(d, ..) | I::Both(d, _) | I::Float(_, d, _) if !uses.contains(d)) || matches!(i, I::Arith(Op::Rem, ..))); n -= o.len() } if n == 0 { break }
    }
    let have: HashSet<V> = all[b].iter().filter_map(|i| i.def()).collect(); let mut out: Vec<(V, (V, bool))> = out.into_iter().filter(|o| !have.contains(&o.0)).collect(); out.sort_unstable();
    let (live, next) = (live_in(&f.blocks, f.regs), c.last()?.next()); for (s, (v, up)) in out { for t in &next { let t = *t as usize; if live[t][s as usize / 64] >> (s % 64) & 1 == 0 { continue }
        let half = I::Half(s, v, up); if (0..f.blocks.len()).filter(|q| f.blocks[*q].last().is_some_and(|i| i.next().contains(&(t as u32)))).count() == 1 && t != b { all[t].insert(0, half) } else { let k = all[b].len() - 1; all[b].insert(k, half); break } } }
    (cost(&all[b]) < cost(c)).then_some(all)
}
/// Dividing and square roots take many times as long as the rest, and two at once take as long as one.
fn dear(i: &I) -> bool { matches!(i, I::Arith(Op::Div, NK::F, ..) | I::Float(FO::Sqrt, ..)) }
/// Two of them that do not wait for each other become one, together with what leads to them. The block gets a new order for that.
fn twins(c: &[I], sets: &[u32], regs: &mut u32, wide: &mut Vec<bool>) -> Option<Vec<I>> {
    if c.len() > 1500 { return None } let n = c.len();
    // who has to come before whom
    let mut at: HashMap<V, usize> = HashMap::new(); let mut deps: Vec<Vec<usize>> = Vec::with_capacity(n); let mut chain: Option<usize> = None; let mut puts: Vec<usize> = vec![]; let (mut reads, mut writes): (HashMap<u32, Vec<usize>>, HashMap<u32, usize>) = Default::default();
    for (k, i) in c.iter().enumerate() {
        let mut d = vec![]; let mut single = true; i.look(|u| { single &= sets.get(u as usize) == Some(&1); if let Some(j) = at.get(&u) { d.push(*j) } }, |_| {}); if let Some(v) = i.def() { single &= sets.get(v as usize) == Some(&1); at.insert(v, k); }
        match i {
            I::Get(_, _, f) | I::Get2(_, _, f) if single => { for f in *f..=*f + matches!(i, I::Get2(..)) as u32 { d.extend(writes.get(&f)); reads.entry(f).or_default().push(k) } d.extend(chain) }
            I::Put(_, f, _) | I::Put2(_, f, _) if single => { for f in *f..=*f + matches!(i, I::Put2(..)) as u32 { d.extend(writes.get(&f)); d.extend(reads.remove(&f).unwrap_or_default()); writes.insert(f, k); } d.extend(chain); puts.push(k) }
            I::Const(..) | I::Arith(_, NK::F, ..) | I::Arith2(..) | I::Float(..) | I::Both(..) | I::Sum2(..) | I::Half(..) | I::Join(..) | I::Sqrt2(..) | I::Load2(..) | I::Sums(..) | I::Conv(_, NK::F, ..) if single && !matches!(i, I::Arith(Op::Rem, ..)) => {}
            // everything else keeps its order, and the order with all reading and writing of fields
            _ => { d.extend(chain); d.append(&mut puts); for r in reads.values() { d.extend(r) } reads.clear(); writes.clear(); chain = Some(k) }
        }
        d.sort_unstable(); d.dedup(); deps.push(d)
    }
    let mut uses: HashMap<V, u32> = HashMap::new(); let mut users: HashMap<V, Vec<usize>> = HashMap::new(); for (k, i) in c.iter().enumerate() { i.uses(|u| { *uses.entry(u).or_default() += 1; let l = users.entry(u).or_default(); if l.last() != Some(&k) { l.push(k) } }) } for i in c { if let Some(d) = i.def() { uses.entry(d).or_default(); } }
    let mut with: Vec<Option<usize>> = vec![None; n];
    // is there a way back from `a` to `b`? Twins count as one
    let before = |with: &[Option<usize>], a: usize, b: usize| -> bool { let mut seen = vec![false; n]; let mut st = vec![a]; if let Some(t) = with[a] { st.push(t) } while let Some(x) = st.pop() { if x == b { return true } if std::mem::replace(&mut seen[x], true) { continue } st.extend(&deps[x]); st.extend(with[x]) } false };
    let calls: Vec<usize> = (0..n).filter(|k| matches!(c[*k], I::Call(..) | I::CallV(..) | I::Rt(..) | I::Pack(_))).collect(); let all: Vec<usize> = (0..n).filter(|k| matches!(c[*k], I::Arith(Op::Div, NK::F, ..)) && single(&c[*k], sets)).chain((0..n).filter(|k| matches!(c[*k], I::Float(FO::Sqrt, ..)) && single(&c[*k], sets))).collect();
    for (p, a) in all.iter().enumerate() { if with[*a].is_some() { continue } for b in &all[p + 1..] {
        if with[*b].is_some() || std::mem::discriminant(&c[*a]) != std::mem::discriminant(&c[*b]) || calls.iter().any(|k| (*a.min(b)..=*a.max(b)).contains(k)) || before(&with, *a, *b) || before(&with, *b, *a) { continue }
        // and as far as both do the same, back to where the numbers come from and on to who uses them
        let mut st = vec![(*a, *b, true)]; while let Some((x, y, sure)) = st.pop() {
            let ok = |x: usize, y: usize| with[x].is_none() && with[y].is_none() && x != y && single(&c[x], sets) && single(&c[y], sets) && !calls.iter().any(|k| (x.min(y)..=x.max(y)).contains(k)) && !before(&with, x, y) && !before(&with, y, x);
            if !ok(x, y) { continue } let node = |u: V| at.get(&u).copied(); let same = |x: usize, y: usize| match (&c[x], &c[y]) { (I::Arith(o, NK::F, ..), I::Arith(p, NK::F, ..)) => o == p && *o != Op::Rem, (I::Get(..), I::Get(..)) => uses[&c[x].def().unwrap()] == 1 && uses[&c[y].def().unwrap()] == 1, (I::Float(FO::Sqrt, ..), I::Float(FO::Sqrt, ..)) | (I::Sum2(..), I::Sum2(..)) => true, _ => false };
            // operands that are one number, or that can be made together
            let good = |u: V, v: V| u == v || matches!((node(u), node(v)), (Some(j), Some(k)) if with[j] == Some(k) || same(j, k) && ok(j, k)); let mut next = vec![];
            match (&c[x], &c[y]) {
                (I::Arith(o, _, _, u, v, _), I::Arith(p, _, _, s, t, _)) if o == p => { let n = good(*u, *s) as u32 + good(*v, *t) as u32; if !sure && n < 2 || n == 0 && !matches!(o, Op::Div) { continue } for (u, s) in [(u, s), (v, t)] { if let (Some(j), Some(k)) = (node(*u), node(*s)) { if u != s && same(j, k) { next.push((j, k, false)) } } } }
                (I::Float(..), I::Float(..)) => { let (Some(u), Some(s)) = (operand(&c[x]), operand(&c[y])) else { continue }; if let (Some(j), Some(k)) = (node(u), node(s)) { if u != s && same(j, k) { next.push((j, k, true)) } } }
                (I::Get(..), I::Get(..)) | (I::Sum2(..), I::Sum2(..)) => {} _ => continue }
            with[x] = Some(y); with[y] = Some(x); let (dx, dy) = (c[x].def().unwrap(), c[y].def().unwrap()); st.extend(next);
            for j in users.get(&dx).into_iter().flatten() { for k in users.get(&dy).into_iter().flatten() { if let (I::Arith(o, NK::F, _, u, v, _), I::Arith(p, NK::F, _, s, t, _)) = (&c[*j], &c[*k]) { if o == p && *o != Op::Rem && ((*u == dx) == (*s == dy)) && ((*v == dx) == (*t == dy)) { st.insert(0, (*j, *k, false)) } } } }
        }
        break } }
    if with.iter().all(|w| w.is_none()) { return None }
    // the new order: as before, but whatever is needed comes first
    let mut o: Vec<I> = Vec::with_capacity(n + 16); let mut done = vec![false; n]; let mut have: HashMap<(V, V), V> = HashMap::new(); let mut both: HashMap<V, V> = HashMap::new(); let mut joins: HashMap<(V, V), V> = HashMap::new(); let mut new = |wide: &mut Vec<bool>| { *regs += 1; wide.resize(*regs as usize, false); wide[*regs as usize - 1] = true; *regs - 1 };
    for k in 0..n { let mut st = vec![(k, false)]; while let Some((x, ready)) = st.pop() {
        if done[x] { continue } let t = with[x]; if !ready { st.push((x, true)); for d in deps[x].iter().chain(t.iter().flat_map(|t| &deps[*t])).rev() { if !done[*d] && Some(*d) != t && *d != x { st.push((*d, false)) } } continue }
        done[x] = true; let Some(t) = t else { o.push(c[x].clone()); continue }; done[t] = true; let (x, y) = (x.min(t), x.max(t));
        let mut two = |a: V, b: V, o: &mut Vec<I>, have: &HashMap<(V, V), V>, wide: &mut Vec<bool>| if let Some(v) = have.get(&(a, b)) { *v } else if a == b { *both.entry(a).or_insert_with(|| { let v = new(wide); o.push(I::Both(v, a)); v }) } else { *joins.entry((a, b)).or_insert_with(|| { let v = new(wide); o.push(I::Join(v, a, b)); v }) };
        let (v, a, b) = match (&c[x], &c[y]) {
            (I::Arith(op, _, a, u, v, _), I::Arith(_, _, b, s, t, _)) => { let l = two(*u, *s, &mut o, &have, wide); let h = two(*v, *t, &mut o, &have, wide); let r = new(wide); o.push(I::Arith2(*op, r, l, h)); (r, *a, *b) }
            (I::Get(a, u, f), I::Get(b, s, g)) => { let r = new(wide); o.push(I::Load2(r, *u, *f, *s, *g)); (r, *a, *b) } (I::Sum2(a, u), I::Sum2(b, s)) => { let r = new(wide); o.push(I::Sums(r, *u, *s)); (r, *a, *b) }
            (I::Float(_, a, u), I::Float(_, b, s)) => { let l = two(*u, *s, &mut o, &have, wide); let r = new(wide); o.push(I::Sqrt2(r, l)); (r, *a, *b) } _ => unreachable!("only the same work has a twin") };
        have.insert((a, b), v); o.push(I::Half(a, v, false)); o.push(I::Half(b, v, true))
    } }
    Some(o)
}
fn operand(i: &I) -> Option<V> { let mut r = None; i.uses(|u| r = Some(u)); r }
fn single(i: &I, sets: &[u32]) -> bool { let mut ok = true; i.uses(|u| ok &= sets.get(u as usize) == Some(&1)); ok && i.def().is_none_or(|d| sets.get(d as usize) == Some(&1)) }
/// The field that an instruction reads or writes.
fn field(i: &I) -> Option<u32> { match i { I::Get(_, _, f) | I::Put(_, f, _) => Some(*f), _ => None } }
