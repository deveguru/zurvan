//! Typed tree to register code: one copy of a generic function per set of types, and exact ownership of every value.
use crate::{ast::Op, diag::*, ir::*, rt, types::*};
use std::collections::HashMap;

#[derive(Clone, Copy)] struct Val { r: V, own: bool }
#[derive(Clone, Copy, PartialEq)] enum Cl { Reg(V), Prov(u32) }
struct Loop { brk: u32, cont: u32, depth: usize }
struct Fb { blocks: Vec<Vec<I>>, cur: usize, regs: u32, clean: Vec<Cl>, loops: Vec<Loop>, base: u32, outs: Vec<V>, sure: std::collections::HashSet<V> }
type Key = (u32, Vec<Ty>, bool);
/// The place of an element that is certainly there.
pub const INSIDE: Site = Site::MAX;
pub struct Lw<'a> { p: &'a Prog, files: &'a Files, out: IProg, done: HashMap<Key, u32>, todo: Vec<(Key, u32)>, strs: HashMap<String, u32>, tys: HashMap<Ty, u32>, sites: HashMap<(u32, u32), u32>, ta: Vec<Ty>, f: Fb, plain: bool, part: HashMap<u32, Vec<(String, u32)>> }

/// `part`: files of packages that may use a service only in part. Every call there that reaches such a service is put between
/// two marks, also inside of functions without a name, so the limit goes along wherever the code is run.
pub fn lower(p: &Prog, files: &Files, part: HashMap<u32, Vec<(String, u32)>>) -> IProg {
    let f = Lw::fb(0, vec![]);
    let mut l = Lw { p, files, out: IProg::default(), done: HashMap::new(), todo: vec![], strs: HashMap::new(), tys: HashMap::new(), sites: HashMap::new(), ta: vec![], f, plain: crate::opt::without("switch"), part };
    l.out.ops = p.ops.iter().map(|o| o.name.clone()).collect();
    l.out.error_ty = l.tid(&Ty::Adt(ERROR, vec![]));
    if let Some(m) = p.main { l.out.main = Some(l.func((m, vec![], false))) }
    for t in &p.tests {
        let f = l.func((t.f, vec![], false));
        let params = p.fns[t.f as usize].sig.ps.iter().zip(&t.ranges).map(|(x, r)| (l.tid(&x.1), *r)).collect();
        l.out.tests.push(ITest { name: t.name.clone(), f, params, real: t.real, at: files.at(t.sp) });
    }
    while let Some((k, id)) = l.todo.pop() { l.body(k, id) }
    l.out
}

fn visit(e: &TE, f: &mut dyn FnMut(&TE) -> bool) -> bool {
    if f(e) { return true }
    let mut any = |v: &[TE]| v.iter().any(|x| visit(x, f));
    match &e.k {
        TK::Concat(v) | TK::List(v) | TK::New(_, _, v) | TK::Op(_, v) => any(v),
        TK::Map(v) => v.iter().any(|(a, b)| visit(a, f) || visit(b, f)),
        TK::Call(_, _, a) => a.iter().any(|x| match x { TArg::Val(v) => visit(v, f), TArg::Mut(_) => true }),
        TK::CallV(g, a) => visit(g, f) || a.iter().any(|x| visit(x, f)),
        TK::Field(a, _) | TK::Neg(a) | TK::Not(a) | TK::Conv(a) | TK::Discard(a) => visit(a, f),
        TK::Index(a, b) | TK::Bin(_, a, b) => visit(a, f) || visit(b, f),
        TK::If(a, b, c) => visit(a, f) || visit(b, f) || c.as_ref().is_some_and(|c| visit(c, f)),
        TK::Match(s, v) => visit(s, f) || v.iter().any(|a| a.guard.as_ref().is_some_and(|g| visit(g, f)) || visit(&a.body, f)),
        TK::Block(v, l) => v.iter().any(|s| match s { TS::Set(..) => true, TS::Let(_, x) | TS::Expr(x) | TS::Assert(x, _) => visit(x, f), TS::While(a, b) => visit(a, f) || visit(b, f), TS::Range { lo, hi, body, .. } => visit(lo, f) || visit(hi, f) || visit(body, f), TS::Each { list, body, .. } => visit(list, f) || visit(body, f) }) || l.as_ref().is_some_and(|l| visit(l, f)),
        TK::Return(v) => v.as_ref().is_some_and(|v| visit(v, f)),
        TK::Provide(_, b) => visit(b, f),
        _ => false,
    }
}
/// May change a variable of this function while it is evaluated.
fn changes(e: &TE) -> bool { visit(e, &mut |_| false) }

impl Lw<'_> {
    fn fb(params: u32, locals: Vec<Ty>) -> Fb { let n = locals.len() as u32; Fb { blocks: vec![vec![]], cur: 0, regs: params + n, clean: vec![], loops: vec![], base: params, outs: vec![], sure: Default::default() } }
    fn func(&mut self, k: Key) -> u32 {
        if let Some(i) = self.done.get(&k) { return *i }
        let i = self.out.fns.len() as u32; self.out.fns.push(IFn { name: self.p.fns[k.0 as usize].sig.name.clone(), closure: k.2, ..Default::default() });
        self.done.insert(k.clone(), i); self.todo.push((k, i)); i
    }
    fn body(&mut self, k: Key, id: u32) {
        let p = self.p; let t = &p.fns[k.0 as usize]; self.ta = k.1.clone();
        if k.2 {
            // a function used as a value: the first parameter is the closure itself
            let n = t.sig.ps.len() as u32; self.f = Self::fb(n + 1, vec![]); let args: Vec<V> = (1..=n).collect(); let d = self.reg();
            if t.sig.ext { self.ext(d, &t.sig.name.clone(), args, &k.1, t.sig.sp) } else { let f = self.func((k.0, k.1, false)); self.i(I::Call(d, f, args)) }
            self.i(I::Ret(d)); return self.finish(id, n + 1, true);
        }
        let n = t.sig.ps.len() as u32; self.out.fns[id as usize].moved = t.sig.ps.iter().enumerate().map(|p| (p.1.2 as u64) << p.0.min(63)).sum(); let locals = t.locals.iter().map(|t| t.subst(&k.1)).collect();
        self.f = Self::fb(0, locals); self.f.outs = t.sig.ps.iter().enumerate().filter(|p| p.1.2).map(|p| p.0 as V).collect();
        let b = t.body.as_ref().expect("checked body"); let v = self.e(b); self.ret(v, b); self.finish(id, n, false);
    }
    fn finish(&mut self, id: u32, params: u32, closure: bool) { let f = std::mem::replace(&mut self.f, Self::fb(0, vec![])); let o = &mut self.out.fns[id as usize]; o.params = params; o.regs = f.regs; o.blocks = f.blocks; o.closure = closure; for b in &mut o.blocks { if !matches!(b.last(), Some(I::Jmp(_) | I::Br(..) | I::Ret(_) | I::Switch(..))) { b.push(I::Ret(0)) } } }

    // ---- small helpers
    fn i(&mut self, i: I) { let c = self.f.cur; self.f.blocks[c].push(i) }
    fn reg(&mut self) -> V { self.f.regs += 1; self.f.regs - 1 }
    fn blk(&mut self) -> u32 { self.f.blocks.push(vec![]); self.f.blocks.len() as u32 - 1 }
    fn at(&mut self, b: u32) { self.f.cur = b as usize }
    fn konst(&mut self, v: i64) -> V { let r = self.reg(); self.i(I::Const(r, v)); r }
    fn t(&self, t: &Ty) -> Ty { t.subst(&self.ta) }
    fn is_ref(&self, t: &Ty) -> bool { self.t(t).is_ref() }
    /// Always an object; only a variant without values is something else.
    fn sure(&self, t: &Ty) -> bool { match self.t(t) { Ty::Str | Ty::List(_) | Ty::Map(..) | Ty::Fn(..) => true, Ty::Adt(id, _) => self.p.adts[id as usize].is_struct, _ => false } }
    fn dup(&mut self, r: V, t: &Ty) { let s = self.sure(t); self.i(I::Dup(r, s)) }
    fn uniq(&mut self, r: V, s: bool) { self.i(I::Uniq(r, r, s)) }
    fn str(&mut self, s: &str) -> u32 { if let Some(i) = self.strs.get(s) { return *i } let i = self.out.strs.len() as u32; self.out.strs.push(s.into()); self.strs.insert(s.into(), i); i }
    fn site(&mut self, sp: Span) -> u32 { if let Some(i) = self.sites.get(&(sp.f, sp.s)) { return *i } let i = self.out.sites.len() as u32; self.out.sites.push(self.files.at(sp)); self.sites.insert((sp.f, sp.s), i); i }
    fn tid(&mut self, t: &Ty) -> u32 {
        let t = self.t(t); if let Some(i) = self.tys.get(&t) { return *i }
        let i = self.out.types.len() as u32; self.out.types.push(RT::Unit); self.tys.insert(t.clone(), i);
        let r = match &t { Ty::Bool => RT::Bool, Ty::Int(k) => RT::Int(*k), Ty::F64 => RT::F64, Ty::Str => RT::Str, Ty::List(a) => RT::List(self.tid(a)), Ty::Map(a, b) => { let a = self.tid(a); RT::Map(a, self.tid(b)) }
            Ty::Adt(id, a) => { let d = self.p.adts[*id as usize].clone(); RT::Adt { name: d.name, st: d.is_struct, vars: d.vars.iter().map(|(n, fs)| (n.clone(), fs.iter().map(|(f, t)| (f.clone(), self.tid(&t.subst(a)))).collect())).collect() } }
            Ty::Fn(..) => RT::Fn, _ => RT::Unit };
        self.out.types[i as usize] = r; i
    }
    fn nk(&self, t: &Ty) -> NK { match self.t(t) { Ty::Int(k) => NK::I(k), Ty::F64 => NK::F, Ty::Bool => NK::I(IK::I64), _ => NK::I(IK::I64) } }
    fn limits(&self, needs: &[u32], sp: Span) -> Vec<u32> { self.part.get(&sp.f).map_or(vec![], |l| l.iter().filter(|l| needs.iter().any(|n| self.p.svcs[*n as usize].name == l.0)).map(|l| l.1).collect()) }
    fn limit(&mut self, l: &[u32], sp: Span) { for i in l { let (d, k) = (self.reg(), self.konst(*i as i64)); self.rt(d, "%limit", vec![k], sp) } }
    fn unlimit(&mut self, l: &[u32], sp: Span) { for _ in l { let d = self.reg(); self.rt(d, "%unlimit", vec![], sp) } }
    fn rt(&mut self, d: V, n: &str, a: Vec<V>, sp: Span) { let s = self.site(sp); self.i(I::Rt(d, rt::id(n), a, s)) }
    fn ext(&mut self, d: V, n: &str, mut a: Vec<V>, ta: &[Ty], sp: Span) {
        // what a machine does in one instruction needs no call
        let bits = match n { "bit_and" => BO::And, "bit_or" => BO::Or, "bit_xor" => BO::Xor, "wrap_add" => BO::Add, "wrap_sub" => BO::Sub, "wrap_mul" => BO::Mul, "wrap_shift_left" => BO::Shl, "wrap_shift_right" => BO::Shr, _ => { match n { "f64.sqrt" => return self.i(I::Float(FO::Sqrt, d, a[0])), "f64.floor" => return self.i(I::Float(FO::Floor, d, a[0])), "f64.ceil" => return self.i(I::Float(FO::Ceil, d, a[0])), "List.len" | "str.bytes" => return self.i(I::Len(d, a[0])), "List.push" => { if self.is_ref(&ta[0]) { self.dup(a[1], &ta[0]) } let e = self.t(&ta[0]).elem(); self.i(I::Push(a[0], a[1], e)); return self.i(I::Const(d, 0)) } _ => {} } for t in ta { let i = self.tid(t); a.push(self.konst(i as i64)) } return self.rt(d, n, a, sp) } };
        let Ty::Int(k) = self.t(&ta[0]) else { unreachable!() }; self.i(I::Bits(bits, k, d, a[0], a[1]))
    }
    fn owned(&mut self, r: V, t: &Ty) -> Val { if self.is_ref(t) { self.own(r, t); Val { r, own: true } } else { Val { r, own: false } } }
    /// This register has to be freed at the end of the block.
    fn own(&mut self, r: V, t: &Ty) { if self.sure(t) { self.f.sure.insert(r); } self.f.clean.push(Cl::Reg(r)) }
    fn drop(&mut self, r: V) { let s = self.f.sure.contains(&r); self.i(I::Drop(r, s)) }
    fn forget(&mut self, r: V) { let i = self.f.clean.iter().rposition(|c| *c == Cl::Reg(r)).expect("owned value"); self.f.clean.remove(i); }
    /// Hands the value over: afterwards the receiver owns it.
    fn take(&mut self, v: Val, t: &Ty) -> V { if v.own { self.forget(v.r) } else if self.is_ref(t) { self.dup(v.r, t) } v.r }
    fn release(&mut self, v: Val) { if v.own { self.forget(v.r); self.drop(v.r) } }
    fn unwind(&mut self, depth: usize) { for c in self.f.clean[depth..].to_vec().into_iter().rev() { match c { Cl::Reg(r) => self.drop(r), Cl::Prov(n) => { let (d, n) = (self.reg(), self.konst(n as i64)); self.i(I::Rt(d, rt::id("%unprovide"), vec![n], 0)) } } } }
    fn leave(&mut self, depth: usize) { self.unwind(depth); self.f.clean.truncate(depth) }
    fn ret(&mut self, v: Val, e: &TE) { let r = self.take(v, &e.ty); self.unwind(0); for (i, o) in self.f.outs.clone().into_iter().enumerate() { let l = self.f.base + o; self.i(I::Out(i as u32, l)) } self.i(I::Ret(r)); let b = self.blk(); self.at(b) }
    /// Evaluates several values from left to right; a value stays what it was even if a later one changes the variable.
    fn many(&mut self, v: &[&TE], own: bool) -> Vec<Val> {
        let mut o = vec![];
        for (i, e) in v.iter().enumerate() {
            let mut x = self.e(e);
            if !x.own && (own || v[i + 1..].iter().any(|l| changes(l))) { let r = self.reg(); self.i(I::Mov(r, x.r)); if self.is_ref(&e.ty) { self.dup(r, &e.ty) } x = self.owned(r, &e.ty) }
            o.push(x)
        }
        o
    }

    // ---- places
    /// Makes everything on the way unshared; returns the container and the last step.
    fn walk(&mut self, p: &Place) -> (V, Vec<(V, u8)>) {
        // element positions first, they may themselves read the variable
        let mut ix = vec![];
        for s in &p.steps { ix.push(match s { Step::Field(i) => (*i as V, 0), Step::Idx(e, _) => { let v = self.e(e); let r = self.reg(); self.i(I::Mov(r, v.r)); (r, 1) } Step::Key(e) => { let v = self.many(&[e], true)[0]; (v.r, 2) } }) }
        (self.f.base + p.local as V, ix)
    }
    fn raw_get(&mut self, c: V, s: (V, u8), kt: u32, sp: Span) -> V { let d = self.reg(); match s.1 { 0 => self.i(I::Get(d, c, s.0)), 1 => { let st = self.site(sp); self.i(I::At(d, c, s.0, st, kt as u8)) } _ => { let t = self.konst(kt as i64); self.rt(d, "%map_at", vec![c, s.0, t], sp) } } d }
    fn raw_put(&mut self, c: V, s: (V, u8), v: V, kt: u32) { match s.1 { 0 => self.i(I::Put(c, s.0, v)), 1 => self.i(I::AtPut(c, s.0, v, kt as u8)), _ => { let (d, t) = (self.reg(), self.konst(kt as i64)); self.i(I::Rt(d, rt::id("%map_raw"), vec![c, s.0, v, t], 0)) } } }
    /// For a key its type, for a position how the list keeps its elements.
    fn kts(&mut self, p: &Place) -> Vec<u32> { p.steps.iter().map(|s| match s { Step::Key(e) => self.tid(&e.ty), Step::Idx(_, t) => self.t(t).elem() as u32, _ => 0 }).collect() }
    /// The unshared container that holds the last step of `p` (which has at least one step).
    fn holder(&mut self, root: V, ix: &[(V, u8)], kt: &[u32], sp: Span) -> V {
        self.uniq(root, true); let mut c = root;
        for k in 0..ix.len() - 1 { let ch = self.raw_get(c, ix[k], kt[k], sp); self.uniq(ch, true); self.raw_put(c, ix[k], ch, kt[k]); c = ch }
        c
    }
    fn drop_keys(&mut self, p: &Place, ix: &[(V, u8)]) { for (s, i) in p.steps.iter().zip(ix) { if let Step::Key(e) = s { if self.is_ref(&e.ty) { self.release(Val { r: i.0, own: true }) } } } }
    fn set(&mut self, p: &Place, op: Option<Op>, val: &TE, sp: Span) {
        let str_add = op == Some(Op::Add) && self.t(&p.ty) == Ty::Str;
        let v = self.many(&[val], true)[0]; let (root, ix) = self.walk(p); let kt = self.kts(p); let rf = self.is_ref(&p.ty);
        if str_add {
            let c = if ix.is_empty() { self.uniq(root, true); root } else { let h = self.holder(root, &ix, &kt, sp); let l = ix.len() - 1; let ch = self.raw_get(h, ix[l], kt[l], sp); self.uniq(ch, true); self.raw_put(h, ix[l], ch, kt[l]); ch };
            let d = self.reg(); self.rt(d, "str.push", vec![c, v.r], sp); self.release(v); return self.drop_keys(p, &ix);
        }
        if ix.is_empty() {
            if let Some(op) = op { let (k, s) = (self.nk(&p.ty), self.site(sp)); self.i(I::Arith(op, k, root, root, v.r, s)) }
            else { let r = self.take(v, &p.ty); if rf { let s = self.sure(&p.ty); self.i(I::Drop(root, s)) } self.i(I::Mov(root, r)) }
            return;
        }
        let h = self.holder(root, &ix, &kt, sp); let l = ix.len() - 1; let last = ix[l];
        if let Some(op) = op { let o = self.raw_get(h, last, kt[l], sp); let (d, k, s) = (self.reg(), self.nk(&p.ty), self.site(sp)); self.i(I::Arith(op, k, d, o, v.r, s)); self.raw_put(h, last, d, kt[l]) }
        else {
            let r = self.take(v, &p.ty);
            if last.1 == 2 { let (d, a, b) = (self.reg(), self.konst(kt[l] as i64), self.tid(&p.ty)); let b = self.konst(b as i64); self.rt(d, "%map_set", vec![h, last.0, r, a, b], sp) }
            else { let o = self.raw_get(h, last, kt[l], sp); self.raw_put(h, last, r, kt[l]); if rf { let s = self.sure(&p.ty); self.i(I::Drop(o, s)) } }
        }
        self.drop_keys(p, &ix)
    }

    // ---- statements
    fn stmt(&mut self, s: &TS) {
        match s {
            TS::Let(l, x) => { let v = self.e(x); let r = self.take(v, &x.ty); let d = self.f.base + *l as V; self.i(I::Mov(d, r)); if self.is_ref(&x.ty) { self.own(d, &x.ty) } }
            TS::Set(p, op, v, sp) => self.set(p, *op, v, *sp),
            TS::Expr(x) => { let v = self.e(x); self.release(v) }
            TS::While(c, b) => {
                let (h, body, end) = (self.blk(), self.blk(), self.blk()); self.i(I::Jmp(h)); self.at(h); let v = self.e(c); self.i(I::Br(v.r, body, end)); self.at(body);
                let again = self.blk(); self.looped(b, end, again); self.i(I::Jmp(again)); self.at(again); self.i(I::Poll); self.i(I::Jmp(h)); self.at(end)
            }
            TS::Range { var, lo, hi, inc, body } => {
                let v = self.many(&[lo, hi], false); let (i, h) = (self.f.base + *var as V, self.reg()); let c = self.reg(); self.i(I::Mov(c, v[0].r)); self.i(I::Mov(h, v[1].r)); let k = self.nk(&lo.ty);
                let (hd, bd, nx, st, end) = (self.blk(), self.blk(), self.blk(), self.blk(), self.blk()); let t = self.reg();
                self.i(I::Jmp(hd)); self.at(hd); self.i(I::Cmp(if *inc { Op::Le } else { Op::Lt }, k, t, c, h)); self.i(I::Br(t, bd, end)); self.at(bd); self.i(I::Mov(i, c));
                self.looped(body, end, nx); self.i(I::Jmp(nx)); self.at(nx);
                // `..=` may end at the largest number, so it asks before it goes on; the test at the top is then only for the first turn
                if *inc { self.i(I::Cmp(Op::Lt, k, t, c, h)); self.i(I::Br(t, st, end)) } else { self.i(I::Jmp(st)) } self.at(st);
                let one = self.konst(1); self.step(c, one); self.i(I::Poll); self.i(I::Jmp(if *inc { bd } else { hd })); self.at(end)
            }
            TS::Each { var, list, body } => {
                let l = self.many(&[list], true)[0]; let (i, n, t) = (self.konst(0), self.reg(), self.reg()); self.i(I::Len(n, l.r)); let (hd, bd, nx, end) = (self.blk(), self.blk(), self.blk(), self.blk());
                self.i(I::Jmp(hd)); self.at(hd); self.i(I::Cmp(Op::Lt, NK::I(IK::I64), t, i, n)); self.i(I::Br(t, bd, end)); self.at(bd); let v = self.f.base + *var as V; let Ty::List(et) = self.t(&list.ty) else { unreachable!() }; self.i(I::At(v, l.r, i, INSIDE, et.elem()));
                self.looped(body, end, nx); self.i(I::Jmp(nx)); self.at(nx); let one = self.konst(1); self.step(i, one); self.i(I::Poll); self.i(I::Jmp(hd)); self.at(end); self.release(l)
            }
            TS::Assert(x, _) => {
                let (ok, bad) = (self.blk(), self.blk());
                if let TK::Bin(op @ (Op::Eq | Op::Ne | Op::Lt | Op::Le | Op::Gt | Op::Ge), a, b) = &x.k {
                    let v = self.many(&[a, b], false); let c = self.cmp(*op, &a.ty, v[0].r, v[1].r, x.sp); self.i(I::Br(c, ok, bad)); self.at(bad);
                    let (t, o, d) = (self.tid(&a.ty), self.konst(*op as i64), self.reg()); let t = self.konst(t as i64); self.rt(d, "%assert", vec![o, v[0].r, v[1].r, t], x.sp); self.i(I::Jmp(ok)); self.at(ok); for x in v.into_iter().rev() { self.release(x) }
                } else { let v = self.e(x); self.i(I::Br(v.r, ok, bad)); self.at(bad); let d = self.reg(); self.rt(d, "%assert", vec![], x.sp); self.i(I::Jmp(ok)); self.at(ok) }
            }
        }
    }
    /// One further in a loop that has just compared with its end, so it cannot run over.
    fn step(&mut self, c: V, one: V) { self.i(I::Bits(BO::Step, IK::I64, c, c, one)) }
    fn looped(&mut self, b: &TE, brk: u32, cont: u32) { let depth = self.f.clean.len(); self.f.loops.push(Loop { brk, cont, depth }); let v = self.e(b); self.release(v); self.f.loops.pop(); }
    fn cmp(&mut self, op: Op, t: &Ty, a: V, b: V, sp: Span) -> V {
        let t = self.t(t); let d = self.reg();
        match &t {
            Ty::Int(_) | Ty::F64 | Ty::Bool => { let k = self.nk(&t); self.i(I::Cmp(op, k, d, a, b)) }
            _ if matches!(op, Op::Eq | Op::Ne) => { let i = self.tid(&t); let i = self.konst(i as i64); self.rt(d, "%eq", vec![a, b, i], sp); if op == Op::Ne { self.i(I::Not(d, d)) } }
            _ => { self.rt(d, "%cmp", vec![a, b], sp); let z = self.konst(0); self.i(I::Cmp(op, NK::I(IK::I64), d, d, z)) }
        }
        d
    }

    // ---- expressions
    fn project(&mut self, b: Val, r: V, t: &Ty) -> Val { if b.own { if self.is_ref(t) { self.dup(r, t) } self.release(b); self.owned(r, t) } else { Val { r, own: false } } }
    fn new(&mut self, tag: u32, v: &[&TE]) -> V {
        let vals = self.many(v, false); let mut mask = 0; let regs: Vec<V> = vals.iter().zip(v).enumerate().map(|(i, (x, e))| { if self.is_ref(&e.ty) { mask |= 1u64 << i } self.take(*x, &e.ty) }).collect();
        let d = self.reg(); self.i(I::New(d, tag, mask, regs)); d
    }
    fn e(&mut self, e: &TE) -> Val {
        let plain = |r| Val { r, own: false };
        match &e.k {
            TK::Unit => plain(self.konst(0)),
            TK::Int(v) => plain(self.konst(*v)),
            TK::Bool(v) => plain(self.konst(*v as i64)),
            TK::Float(v) => plain(self.konst(v.to_bits() as i64)),
            TK::Str(s) => { let i = self.str(s); let d = self.reg(); self.i(I::Str(d, i)); plain(d) }
            TK::Local(l) => plain(self.f.base + *l as V),
            TK::Concat(v) => {
                let refs: Vec<&TE> = v.iter().collect(); let vals = self.many(&refs, false); let mut a = vec![];
                for (x, e) in vals.iter().zip(v) { a.push(x.r); let t = self.tid(&e.ty); a.push(self.konst(t as i64)) }
                let d = self.reg(); self.rt(d, "%concat", a, e.sp); for x in vals.into_iter().rev() { self.release(x) } self.owned(d, &Ty::Str)
            }
            TK::List(v) => {
                let refs: Vec<&TE> = v.iter().collect(); let vals = self.many(&refs, false); let Ty::List(et) = self.t(&e.ty) else { unreachable!() }; let mut a = vec![self.konst(et.is_ref() as i64 | (et.elem() as i64) << 1)];
                for (x, e) in vals.iter().zip(v) { a.push(self.take(*x, &e.ty)) } let d = self.reg(); self.rt(d, "%list", a, e.sp); self.owned(d, &e.ty)
            }
            TK::Map(v) => {
                let refs: Vec<&TE> = v.iter().flat_map(|x| [&x.0, &x.1]).collect(); let vals = self.many(&refs, false); let Ty::Map(kt, vt) = self.t(&e.ty) else { unreachable!() };
                let (k, t) = (self.tid(&kt), self.tid(&vt)); let mut a = vec![self.konst(k as i64), self.konst(t as i64)]; for (x, e) in vals.iter().zip(&refs) { a.push(self.take(*x, &e.ty)) }
                let d = self.reg(); self.rt(d, "%map", a, e.sp); self.owned(d, &e.ty)
            }
            TK::New(id, vi, v) => {
                if v.is_empty() && !self.p.adts[*id as usize].is_struct { return Val { r: self.konst((*vi as i64) << 1 | 1), own: false } }
                let refs: Vec<&TE> = v.iter().collect(); let d = self.new(*vi as u32, &refs); self.owned(d, &e.ty)
            }
            TK::FnRef(id, ta) => { let ta = ta.iter().map(|t| self.t(t)).collect(); let f = self.func((*id, ta, true)); let d = self.reg(); self.i(I::New(d, f, 0, vec![])); self.owned(d, &e.ty) }
            TK::Lambda(l) => {
                let id = self.out.fns.len() as u32; self.out.fns.push(IFn { name: "|...|".into(), closure: true, ..Default::default() });
                let n = l.ps.len() as u32; let locals: Vec<Ty> = l.locals.iter().map(|t| self.t(t)).collect(); let inner = Self::fb(n + 1, locals.clone()); let outer = std::mem::replace(&mut self.f, inner);
                for (i, p) in l.ps.iter().enumerate() { let d = self.f.base + *p as V; self.i(I::Mov(d, i as V + 1)) }
                for (i, c) in l.caps.iter().enumerate() { let d = self.f.base + c.1 as V; self.i(I::Get(d, 0, i as u32)) }
                let v = self.e(&l.body); self.ret(v, &l.body); let done = std::mem::replace(&mut self.f, outer); let keep = std::mem::replace(&mut self.f, done); self.finish(id, n + 1, true); self.f = keep;
                let mut mask = 0; let mut a = vec![]; for (i, c) in l.caps.iter().enumerate() { let r = self.f.base + c.0 as V; if locals[c.1].is_ref() { mask |= 1 << i; self.dup(r, &locals[c.1]) } a.push(r) }
                let d = self.reg(); self.i(I::New(d, id, mask, a)); self.owned(d, &e.ty)
            }
            TK::Call(id, ta, args) => {
                let ta: Vec<Ty> = ta.iter().map(|t| self.t(t)).collect(); let sig = &self.p.fns[*id as usize].sig; let ret = sig.ret.subst(&ta); let has_mut = args.iter().any(|a| matches!(a, TArg::Mut(_)));
                let vals: Vec<&TE> = args.iter().filter_map(|a| if let TArg::Val(v) = a { Some(v) } else { None }).collect(); let vs = self.many(&vals, has_mut); let mut vi = vs.iter();
                let (mut a, mut back, mut keys) = (vec![], vec![], vec![]);
                for x in args { match x { TArg::Val(_) => a.push(vi.next().unwrap().r), TArg::Mut(p) => {
                    let (root, ix) = self.walk(p); let kt = self.kts(p); let l = ix.len().wrapping_sub(1);
                    let (h, v) = if ix.is_empty() { (None, root) } else { let h = self.holder(root, &ix, &kt, e.sp); (Some(h), self.raw_get(h, ix[l], kt[l], e.sp)) };
                    if sig.ext { let s = self.sure(&p.ty); self.uniq(v, s); if let Some(h) = h { self.raw_put(h, ix[l], v, kt[l]) } a.push(v) }
                    else { let m = self.reg(); self.i(I::Mov(m, v)); let z = self.konst(0); match h { None => self.i(I::Mov(root, z)), Some(h) => self.raw_put(h, ix[l], z, kt[l]) } a.push(m); back.push((root, h, if h.is_some() { Some((ix[l], kt[l])) } else { None })) }
                    keys.push((p, ix));
                } } }
                let mut vs = vs; let lim = self.limits(&sig.needs, e.sp); self.limit(&lim, e.sp); let d = self.reg(); if sig.ext && sig.name == "List.push" && vs[0].own { let v = vs.pop().unwrap(); self.forget(v.r); let k = self.t(&ta[0]).elem(); self.i(I::Push(a[0], v.r, k)); self.i(I::Const(d, 0)) } else if sig.ext { self.ext(d, &sig.name, a, &ta, e.sp) } else { let f = self.func((*id, ta, false)); self.i(I::Call(d, f, a)) }
                let outs: Vec<V> = (0..back.len()).map(|i| { let r = self.reg(); self.i(I::In(r, i as u32)); r }).collect(); self.unlimit(&lim, e.sp);
                for ((root, h, last), r) in back.into_iter().zip(outs) { match h { None => self.i(I::Mov(root, r)), Some(h) => { let (s, k) = last.unwrap(); self.raw_put(h, s, r, k) } } }
                for (p, ix) in keys.into_iter().rev() { self.drop_keys(p, &ix) }
                for v in vs.into_iter().rev() { self.release(v) } self.owned(d, &ret)
            }
            TK::CallV(g, args) => { let mut v: Vec<&TE> = vec![g]; v.extend(args); let vs = self.many(&v, false); let d = self.reg(); self.i(I::CallV(d, vs[0].r, vs[1..].iter().map(|v| v.r).collect())); for v in vs.into_iter().rev() { self.release(v) } self.owned(d, &e.ty) }
            TK::Op(op, args) => {
                let refs: Vec<&TE> = args.iter().collect(); let vs = self.many(&refs, false); let a: Vec<V> = vs.iter().map(|v| v.r).collect(); let (d, c, o) = (self.reg(), self.reg(), self.konst(*op as i64));
                self.rt(c, "%service", vec![o], e.sp); let (y, n, end) = (self.blk(), self.blk(), self.blk()); self.i(I::Br(c, y, n)); self.at(y); self.i(I::CallV(d, c, a.clone())); let b = self.reg(); self.rt(b, "%back", vec![o, c], e.sp); self.i(I::Jmp(end)); self.at(n);
                let s = &self.p.ops[*op as usize]; if s.ext { let lim = self.limits(&s.needs, e.sp); self.limit(&lim, e.sp); self.rt(d, &s.name, a, e.sp); self.unlimit(&lim, e.sp) } else { self.rt(d, "%missing", vec![o], e.sp) } self.i(I::Jmp(end)); self.at(end); for v in vs.into_iter().rev() { self.release(v) } self.owned(d, &e.ty)
            }
            TK::Field(b, i) => { let v = self.e(b); let d = self.reg(); self.i(I::Get(d, v.r, *i as u32)); self.project(v, d, &e.ty) }
            TK::Index(b, i) => {
                let vs = self.many(&[b, i], false); let d = self.reg();
                if matches!(self.t(&b.ty), Ty::Map(..)) { let k = self.tid(&i.ty); let k = self.konst(k as i64); self.rt(d, "%map_at", vec![vs[0].r, vs[1].r, k], e.sp) } else { let s = self.site(e.sp); let Ty::List(et) = self.t(&b.ty) else { unreachable!() }; self.i(I::At(d, vs[0].r, vs[1].r, s, et.elem())) }
                self.release(vs[1]); self.project(vs[0], d, &e.ty)
            }
            TK::Neg(a) => { let v = self.e(a); let (d, k, s) = (self.reg(), self.nk(&a.ty), self.site(e.sp)); self.i(I::Neg(k, d, v.r, s)); plain(d) }
            TK::Not(a) => { let v = self.e(a); let d = self.reg(); self.i(I::Not(d, v.r)); plain(d) }
            TK::Conv(a) => { let v = self.e(a); let (d, f, t, s) = (self.reg(), self.nk(&a.ty), self.nk(&e.ty), self.site(e.sp)); self.i(I::Conv(f, t, d, v.r, s)); plain(d) }
            TK::Bin(op @ (Op::And | Op::Or), a, b) => { let d = self.reg(); let v = self.e(a); self.i(I::Mov(d, v.r)); let (m, end) = (self.blk(), self.blk()); self.i(if *op == Op::And { I::Br(d, m, end) } else { I::Br(d, end, m) }); self.at(m); let v = self.e(b); self.i(I::Mov(d, v.r)); self.i(I::Jmp(end)); self.at(end); plain(d) }
            TK::Bin(op, a, b) => {
                let vs = self.many(&[a, b], false);
                if matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem) {
                    let d = self.reg();
                    if self.t(&e.ty) == Ty::Str { let t = self.tid(&Ty::Str); let t = self.konst(t as i64); self.rt(d, "%concat", vec![vs[0].r, t, vs[1].r, t], e.sp) } else { let (k, s) = (self.nk(&a.ty), self.site(e.sp)); self.i(I::Arith(*op, k, d, vs[0].r, vs[1].r, s)) }
                    for v in vs.into_iter().rev() { self.release(v) } self.owned(d, &e.ty)
                } else { let d = self.cmp(*op, &a.ty, vs[0].r, vs[1].r, e.sp); for v in vs.into_iter().rev() { self.release(v) } plain(d) }
            }
            TK::If(c, a, b) => {
                let v = self.e(c); let (y, n, end, d) = (self.blk(), self.blk(), self.blk(), self.reg()); self.i(I::Br(v.r, y, n)); self.at(y); self.branch(a, d, end); self.at(n);
                match b { Some(b) => self.branch(b, d, end), None => { self.i(I::Const(d, 0)); self.i(I::Jmp(end)) } } self.at(end); self.owned(d, &e.ty)
            }
            TK::Match(s, arms) => {
                let v = self.many(&[s], arms.iter().any(|a| changes(&a.body)))[0]; let (end, d) = (self.blk(), self.reg()); let starts = self.dispatch(v.r, &s.ty, arms);
                for (ai, a) in arms.iter().enumerate() {
                    if let Some(st) = &starts { let b = st[ai]; self.i(I::Jmp(b)); self.at(b) }
                    let (go, next) = (self.blk(), self.blk());
                    for (i, p) in a.pats.iter().enumerate() {
                        let no = if i + 1 == a.pats.len() { next } else { self.blk() }; let mut b = vec![]; self.test(p, v.r, &s.ty, no, &mut b); let depth = self.f.clean.len();
                        for (l, r, t) in b { let x = self.f.base + l as V; self.i(I::Mov(x, r)); if self.is_ref(&t) { self.dup(x, &t); self.own(x, &t) } }
                        if let Some(g) = &a.guard { let gv = self.e(g); let (y, n) = (self.blk(), self.blk()); self.i(I::Br(gv.r, y, n)); self.at(n); self.unwind(depth); self.i(I::Jmp(no)); self.at(y) }
                        if i + 1 < a.pats.len() { self.i(I::Jmp(go)); self.at(no) } else { self.i(I::Jmp(go)); self.at(go); let x = self.e(&a.body); let r = self.take(x, &a.body.ty); self.i(I::Mov(d, r)); self.leave(depth); self.i(I::Jmp(end)) }
                    }
                    self.at(next)
                }
                self.i(I::Const(d, 0)); self.i(I::Jmp(end)); self.at(end);
                // the result is owned already; free the examined value underneath it
                self.release(v); self.owned(d, &e.ty)
            }
            TK::Block(st, last) => {
                let depth = self.f.clean.len(); for s in st { self.stmt(s) }
                let Some(l) = last else { self.leave(depth); return plain(self.konst(0)) };
                let v = self.e(l); if self.f.clean.len() == depth { return v }
                let r = self.take(v, &l.ty); let d = self.reg(); self.i(I::Mov(d, r)); self.leave(depth); self.owned(d, &l.ty)
            }
            TK::Discard(a) => { let v = self.e(a); self.release(v); plain(self.konst(0)) }
            TK::Return(v) => { let v = v.as_ref().unwrap(); let x = self.e(v); self.ret(x, v); plain(self.konst(0)) }
            TK::Break | TK::Continue => { let l = self.f.loops.last().unwrap(); let (d, t) = (l.depth, if matches!(e.k, TK::Break) { l.brk } else { l.cont }); self.unwind(d); self.i(I::Jmp(t)); let b = self.blk(); self.at(b); plain(self.konst(0)) }
            TK::Provide(v, b) => {
                let mut fs = vec![]; for (op, x) in v { let r = match x { Some(x) => { let y = self.e(x); self.take(y, &x.ty) } None => self.konst(1) }; fs.push(self.konst(*op as i64)); fs.push(r) }
                let d = self.reg(); let n = v.len() as u32; self.rt(d, "%provide", fs, e.sp); self.f.clean.push(Cl::Prov(n)); let depth = self.f.clean.len(); let x = self.e(b); let r = self.take(x, &b.ty); debug_assert_eq!(self.f.clean.len(), depth);
                let d = self.reg(); self.i(I::Mov(d, r)); self.leave(depth - 1); self.owned(d, &b.ty)
            }
        }
    }
    /// Many cases: go straight to the first one that is possible. The tests of the case itself stay as they are.
    fn dispatch(&mut self, r: V, t: &Ty, arms: &[TArm]) -> Option<Vec<u32>> {
        let t = self.t(t); if arms.len() < 4 || self.plain { return None }
        let (lo, n) = match &t {
            Ty::Adt(id, _) if self.p.adts[*id as usize].vars.len() > 3 => (0i128, self.p.adts[*id as usize].vars.len() as i128),
            Ty::Int(k) if *k != IK::U64 => { let mut e: Vec<i128> = vec![]; let mut one = 0; for p in arms.iter().flat_map(|a| &a.pats) { match p { TPat::Int(v) => { e.push(*v as i128); one += 1 } TPat::Range(a, b) => { if *a != k.range().0 { e.push(*a) } if *b != k.range().1 { e.push(*b) } one += 1 } _ => {} } } let (a, b) = (*e.iter().min()?, *e.iter().max()?); if one < 4 || b - a > 512.min(one * 16) { return None } (a, b - a + 1) }
            _ => return None };
        let may = |p: &TPat, v: Option<i128>| match (p, v) { (TPat::Var(_, i, _), Some(v)) => *i as i128 == v, (TPat::Int(i), Some(v)) => *i as i128 == v, (TPat::Range(a, b), Some(v)) => *a <= v && v <= *b, (TPat::Range(a, b), None) => *a < lo || *b >= lo + n, (TPat::Var(..) | TPat::Int(_), None) => false, _ => true };
        let starts: Vec<u32> = arms.iter().map(|_| self.blk()).collect(); let first = |v| arms.iter().position(|a| a.pats.iter().any(|p| may(p, v))).unwrap_or(arms.len() - 1);
        let to = (0..n).map(|i| starts[first(Some(lo + i))]).collect(); let x = if matches!(t, Ty::Adt(..)) { let g = self.reg(); self.i(I::Tag(g, r)); g } else { r };
        self.i(I::Switch(x, lo as i64, to, starts[first(None)])); let dead = self.blk(); self.at(dead); Some(starts)
    }
    fn branch(&mut self, e: &TE, d: V, end: u32) { let v = self.e(e); let r = self.take(v, &e.ty); self.i(I::Mov(d, r)); self.i(I::Jmp(end)) }
    fn test(&mut self, p: &TPat, r: V, t: &Ty, no: u32, b: &mut Vec<(usize, V, Ty)>) {
        let t = self.t(t); let c = match p {
            TPat::Any => return, TPat::Bind(l) => return b.push((*l, r, t)),
            TPat::Range(a, z) => {
                let (k, (lo, hi)) = match t { Ty::Int(k) => (k, k.range()), _ => unreachable!() }; let mut c = None;
                for (op, v, all) in [(Op::Ge, *a, *a == lo), (Op::Le, *z, *z == hi)] { if all { continue } if let Some(c) = c { let y = self.blk(); self.i(I::Br(c, y, no)); self.at(y) } let v = self.konst(v as i64); let d = self.reg(); self.i(I::Cmp(op, NK::I(k), d, r, v)); c = Some(d) }
                match c { Some(c) => c, None => return }
            }
            TPat::Int(v) => { let k = self.konst(*v); self.cmp(Op::Eq, &t, r, k, Span::default()) }
            TPat::Bool(v) => { if *v { r } else { let d = self.reg(); self.i(I::Not(d, r)); d } }
            TPat::Str(s) => { let i = self.str(s); let k = self.reg(); self.i(I::Str(k, i)); self.cmp(Op::Eq, &t, r, k, Span::default()) }
            TPat::Var(id, vi, ps) => {
                let Ty::Adt(_, ta) = &t else { unreachable!() }; let d = &self.p.adts[*id as usize];
                if d.vars.len() > 1 { let (g, k) = (self.reg(), self.konst(*vi as i64)); self.i(I::Tag(g, r)); let c = self.reg(); self.i(I::Cmp(Op::Eq, NK::I(IK::I64), c, g, k)); let y = self.blk(); self.i(I::Br(c, y, no)); self.at(y) }
                for (i, q) in ps.iter().enumerate() { if matches!(q, TPat::Any) { continue } let x = self.reg(); self.i(I::Get(x, r, i as u32)); let ft = d.vars[*vi].1[i].1.subst(ta); self.test(q, x, &ft, no, b) }
                return;
            }
        };
        let y = self.blk(); self.i(I::Br(c, y, no)); self.at(y)
    }
}
