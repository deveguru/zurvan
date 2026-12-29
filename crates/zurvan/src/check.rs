//! Names, types, errors, effects and complete `match`. Produces the typed tree.
use crate::{ast::*, diag::*, pack::{Rules, home_of}, types::*};
use std::collections::{BTreeMap, HashMap};

struct Fx { locals: Vec<Ty>, scopes: Vec<Vec<(String, usize, bool)>>, ret: Ty, loops: u32, caps: Vec<(usize, usize)>, lambda: bool, provide: u32, used: BTreeMap<u32, Span> }
pub struct Ck {
    pub p: Prog, pub errs: Vec<Diag>, adt_ix: HashMap<String, u32>, fn_ix: HashMap<String, u32>, var_ix: HashMap<String, Vec<(u32, usize)>>, svc_ix: HashMap<String, u32>,
    consts: HashMap<String, (Option<TyE>, Expr, Span)>, const_te: HashMap<String, Option<TE>>, sub: Vec<Option<Ty>>, tps: Vec<(String, Option<String>)>, fx: Vec<Fx>, lazy: HashMap<u32, FnD>, queue: Vec<(u32, FnD, bool)>, inner: bool, user: std::ops::Range<u32>, obl: Vec<(Ty, String, Span)>, rules: Rules, std_adts: u32,
}
type R = Res<TE>;
fn te(k: TK, ty: Ty, sp: Span) -> TE { TE { k, ty, sp } }
fn int_name(n: &str) -> Option<IK> { IK::ALL.iter().find(|x| x.1 == n).map(|x| x.0) }
fn is_lit(e: &Expr) -> bool { match &e.k { EK::Int(_) | EK::Float(_) => true, EK::Neg(a) => is_lit(a), EK::Bin(_, a, b) => is_lit(a) && is_lit(b), EK::Dot(_) => true, EK::Name(n) => n == "None", _ => false } }
/// The closest known name, for "did you mean".
fn near<'a>(n: &str, all: impl Iterator<Item = &'a String>) -> Option<String> {
    fn dist(a: &str, b: &str) -> usize {
        let b: Vec<char> = b.chars().collect(); let mut d: Vec<usize> = (0..=b.len()).collect();
        for (i, x) in a.chars().enumerate() { let mut p = d[0]; d[0] = i + 1; for j in 0..b.len() { let t = d[j + 1]; d[j + 1] = (p + (x != b[j]) as usize).min(t + 1).min(d[j] + 1); p = t } }
        d[b.len()]
    }
    all.map(|x| (dist(&n.to_lowercase(), &x.to_lowercase()), x)).filter(|(d, x)| *d <= (n.len().max(x.len()) / 3).max(1)).min().map(|x| x.1.clone())
}

/// `user`: numbers of the program's own files; library and generated code may use private names.
pub fn check(items: Vec<(Item, bool)>, user: std::ops::Range<u32>, rules: Rules) -> (Prog, Vec<Diag>) {
    let mut c = Ck { p: Prog::default(), errs: vec![], adt_ix: HashMap::new(), fn_ix: HashMap::new(), var_ix: HashMap::new(), svc_ix: HashMap::new(), consts: HashMap::new(), const_te: HashMap::new(), sub: vec![], tps: vec![], fx: vec![], lazy: HashMap::new(), queue: vec![], inner: false, user, obl: vec![], rules, std_adts: 0 };
    c.run(items);
    (c.p, c.errs)
}

impl Ck {
    fn e<T>(&mut self, r: Res<T>) -> Option<T> { match r { Ok(v) => Some(v), Err(d) => { if self.errs.len() < 30 { self.errs.push(d) } None } } }
    fn run(&mut self, items: Vec<(Item, bool)>) {
        let dup = |c: &mut Ck, n: &str, sp: Span| { let r = errh::<()>("duplicate", sp, format!("`{n}` is declared twice"), "each name in a project is unique"); c.e(r); };
        // 1. names of types and services
        self.std_adts = items.iter().filter(|x| x.1 && matches!(x.0, Item::Struct { .. } | Item::Enum { .. })).count() as u32;
        for (it, builtin) in &items {
            match it {
                Item::Struct { name, sp, tps, .. } | Item::Enum { name, sp, tps, .. } => {
                    if self.adt_ix.contains_key(name) || self.svc_ix.contains_key(name) || ["List", "Map"].contains(&name.as_str()) { dup(self, name, *sp); continue }
                    self.adt_ix.insert(name.clone(), self.p.adts.len() as u32);
                    self.p.adts.push(AdtD { name: name.clone(), tps: tps.clone(), is_struct: matches!(it, Item::Struct { .. }), vars: vec![] });
                }
                Item::Service { name, sp, .. } => {
                    if self.adt_ix.contains_key(name) || self.svc_ix.contains_key(name) { dup(self, name, *sp); continue }
                    self.svc_ix.insert(name.clone(), self.p.svcs.len() as u32);
                    self.p.svcs.push(SvcD { name: name.clone(), builtin: *builtin, ops: vec![] });
                }
                _ => {}
            }
        }
        // 2. fields, variants and signatures
        let mut bodies = vec![]; let all = std::env::var_os("ZURVAN_CHECK_STD").is_some();
        for (it, builtin) in items {
            self.tps.clear();
            match it {
                Item::Struct { name, tps, fields, .. } => {
                    self.tps = tps.into_iter().map(|t| (t, None)).collect(); let Some(&id) = self.adt_ix.get(&name) else { continue };
                    let fs = fields.iter().filter_map(|(n, t)| { let t = self.ty(t); Some((n.clone(), self.e(t)?)) }).collect();
                    self.p.adts[id as usize].vars = vec![(name, fs)];
                }
                Item::Enum { name, tps, vars, .. } => {
                    self.tps = tps.into_iter().map(|t| (t, None)).collect(); let Some(&id) = self.adt_ix.get(&name) else { continue }; let mut out = vec![];
                    for (i, (v, ts)) in vars.iter().enumerate() {
                        self.var_ix.entry(v.clone()).or_default().push((id, i));
                        out.push((v.clone(), ts.iter().enumerate().filter_map(|(i, t)| { let t = self.ty(t); Some((i.to_string(), self.e(t)?)) }).collect()));
                    }
                    self.p.adts[id as usize].vars = out;
                }
                Item::Service { name, ops, .. } => {
                    let Some(&sid) = self.svc_ix.get(&name) else { continue };
                    for o in ops { let s = self.sig(&o, Some(sid)); if let Some(mut s) = self.e(s) { s.name = format!("{name}.{}", s.name); s.ext = builtin; self.p.svcs[sid as usize].ops.push(self.p.ops.len() as u32); self.p.ops.push(s) } }
                }
                Item::Const { name, sp, ty, val } => { if self.consts.contains_key(&name) { dup(self, &name, sp) } self.consts.insert(name, (ty, val, sp)); }
                Item::Fn(f) => {
                    self.tps = f.tps.clone(); let s = self.sig(&f, None); let Some(s) = self.e(s) else { continue };
                    if self.fn_ix.contains_key(&s.name) { dup(self, &s.name, s.sp); continue }
                    if f.recv.is_none() && (matches!(s.name.as_str(), "str" | "f64" | "bool") || int_name(&s.name).is_some()) { let r = errh::<()>("naming", s.sp, format!("`{}` is a type", s.name), "choose another name"); self.e(r); continue }
                    let id = self.p.fns.len() as u32; self.fn_ix.insert(s.name.clone(), id);
                    if s.name == "main" {
                        self.p.main = Some(id);
                        if !s.ps.is_empty() { let r = errh::<()>("main", s.sp, "`main` takes no parameters", "read them with `Env.args()`"); self.e(r); }
                    }
                    self.p.fns.push(TFn { sig: s, locals: vec![], body: None });
                    if f.body.is_none() && !builtin { let r = err::<()>("syntax", f.sp, "this function has no body"); self.e(r); }
                    if builtin && !all { self.lazy.insert(id, f); } else { bodies.push((id, f, false)) }
                }
                Item::Test(name, f) => {
                    let s = self.sig(&f, None); let Some(mut s) = self.e(s) else { continue };
                    if let Some(n) = s.ps.iter().find_map(|p| self.holds_closed(&p.1, &mut vec![])) { let r = errh::<()>("closed", f.sp, format!("a test cannot make up a `{n}`, it is closed"), "take plain values and make it with the functions of its package"); self.e(r); continue }
                    s.name = format!("test {name}"); let id = self.p.fns.len() as u32;
                    self.p.tests.push(TestD { name, f: id, ranges: f.ps.iter().map(|p| p.range).collect(), real: !f.needs.is_empty(), sp: f.sp });
                    self.p.fns.push(TFn { sig: s, locals: vec![], body: None });
                    bodies.push((id, f, true));
                }
                Item::Route { .. } | Item::Agent { .. } => unreachable!("expanded before checking"),
            }
        }
        let names: Vec<String> = { let mut v: Vec<_> = self.consts.keys().cloned().collect(); v.sort(); v };
        for n in names { let sp = self.consts[&n].2; let r = self.constant(&n, sp); self.e(r); }
        // 3. bodies
        bodies.reverse(); self.queue = bodies;
        while let Some((id, f, test)) = self.queue.pop() {
            self.inner = !self.user.contains(&f.sp.f);
            self.tps = f.tps.clone();
            let Some(b) = f.body else { continue };
            let sig = self.p.fns[id as usize].sig.clone();
            self.fx.push(Fx { locals: vec![], scopes: vec![vec![]], ret: sig.ret.clone(), loops: 0, caps: vec![], lambda: false, provide: 0, used: BTreeMap::new() });
            for (n, t, m) in &sig.ps { self.bind(n, t.clone(), *m); }
            let body = self.fn_body(&b, &sig.ret, f.fails.is_some());
            let body = self.e(body);
            for (t, bound, sp) in std::mem::take(&mut self.obl) { let r = self.bound(&t, &bound, sp); self.e(r); }
            let mut fx = self.fx.pop().unwrap();
            for (s, sp) in std::mem::take(&mut fx.used) {
                if sig.needs.contains(&s) { continue }
                let d = &self.p.svcs[s as usize]; let n = d.name.clone();
                let r: Res<()> = if sig.name == "main" { if d.builtin { continue } errh("not_provided", sp, format!("`{n}` has no implementation here"), format!("wrap the code: `provide {n} {{ ... }} {{ ... }}`")) }
                else if test { errh("needs", sp, format!("this test uses the real `{n}`"), format!("replace it: `provide {n} {{ ... }} {{ ... }}`, or allow the real one: `test \"...\" needs {{ {n} }}`")) }
                else { errh("needs", sp, format!("`{}` uses `{n}` but does not say so", sig.name), format!("add `needs {{ {} }}` before the body", { let mut v: Vec<_> = sig.needs.iter().map(|s| self.p.svcs[*s as usize].name.clone()).collect(); v.push(n.clone()); v.join(", ") })) };
                self.e(r);
            }
            if let Some(mut b) = body {
                let ok = self.errs.is_empty(); let mut z = Zonk { c: self, bad: None }; z.te(&mut b);
                let bad = z.bad; for t in &mut fx.locals { *t = self.zonk(t) }
                if let (Some(sp), true) = (bad, ok) { let r = errh::<()>("unknown_type", sp, "the type of this value cannot be worked out", "write it: `let x: List<i64> = []`"); self.e(r); }
                let t = &mut self.p.fns[id as usize]; t.locals = fx.locals; t.body = Some(b);
            }
            self.sub.clear();
        }
    }
    fn home(&self, sp: Span) -> &str { self.rules.home.get(&sp.f).map_or("", |s| s) }
    /// A closed type is made and opened only at home.
    fn opens(&self, id: u32, sp: Span) -> Res<()> {
        let n = &self.p.adts[id as usize].name; if !self.rules.closed.contains(n) || self.home(sp) == home_of(n) { return Ok(()) }
        errh("closed", sp, format!("`{n}` is closed: only its package makes one or looks inside"), { let mut m: Vec<_> = self.fn_ix.keys().filter(|k| k.starts_with(&format!("{n}.")) && !self.rules.hidden.contains(*k)).cloned().collect(); m.sort(); if m.is_empty() { "it has no functions for others".to_string() } else { format!("use its functions: {}", m.join(", ")) } })
    }
    fn holds_closed(&self, t: &Ty, seen: &mut Vec<u32>) -> Option<String> {
        match t { Ty::List(a) => self.holds_closed(a, seen), Ty::Map(a, b) => self.holds_closed(a, seen).or_else(|| self.holds_closed(b, seen)),
            Ty::Adt(i, a) => { let d = &self.p.adts[*i as usize]; if self.rules.closed.contains(&d.name) { return Some(d.name.clone()) } if seen.contains(i) { return None } seen.push(*i); a.iter().chain(d.vars.iter().flat_map(|v| v.1.iter().map(|f| &f.1))).find_map(|t| self.holds_closed(t, seen)) } _ => None }
    }
    fn fn_body(&mut self, b: &Block, ret: &Ty, fails: bool) -> R {
        let want = if fails { if let Ty::Adt(RESULT, a) = ret { a[0].clone() } else { unreachable!() } } else { ret.clone() };
        let t = self.block(b, Some(&want))?;
        if want == Ty::Unit && !matches!(t.ty, Ty::Unit | Ty::Never | Ty::Err) && !(fails && matches!(self.zonk(&t.ty), Ty::Adt(RESULT, _))) {
            let sp = b.last.as_ref().map_or(b.end, |e| e.sp); let n = self.show(&t.ty);
            if let TK::Block(_, Some(l)) = &t.k { self.unhandled(l)? }
            if matches!(b.last.as_ref().map(|e| &e.k), Some(EK::Bin(Op::Eq, ..))) { return errh("unused", sp, "this comparison does nothing", "set a value with `=`, or check it with `assert`") }
            return errh("type", sp, format!("this value of type `{n}` is not used"), format!("return it with `-> {n}` after the parameters, or drop it with `let _ = ...`"));
        }
        self.finish(t, ret, fails, b.last.as_ref().map_or(b.end, |e| e.sp))
    }
    /// Turns the final value of a function that `fails` into `Ok(value)`.
    fn finish(&mut self, t: TE, ret: &Ty, fails: bool, sp: Span) -> R {
        if t.ty == Ty::Never { return Ok(t) }
        if fails {
            let Ty::Adt(RESULT, a) = ret else { unreachable!() };
            if matches!(self.zonk(&t.ty), Ty::Adt(RESULT, _)) && !matches!(self.zonk(&a[0]), Ty::Adt(RESULT, _)) { return self.fit(t, ret, sp) }
            let t = self.fit(t, &a[0], sp)?; let s = t.sp;
            return Ok(te(TK::New(RESULT, 0, vec![t]), ret.clone(), s));
        }
        self.fit(t, ret, sp)
    }
    fn sig(&mut self, f: &FnD, svc: Option<u32>) -> Res<Sig> {
        let mut ps = vec![];
        for p in &f.ps {
            let t = if p.name == "self" {
                let Some(r) = &f.recv else { return errh("self", p.sp, "`self` is only for methods", "`fn Type.name(self) { }`") };
                let vars = |n: usize| -> Res<Vec<Ty>> { if f.tps.len() < n { errh("generics", p.sp, format!("`{r}` has {n} type parameter(s), the method must name them first"), format!("`fn {r}.{}<T>(self)`", f.name)) } else { Ok((0..n as u32).map(Ty::Param).collect()) } };
                match r.as_str() { "List" => Ty::List(Box::new(vars(1)?[0].clone())), "Map" => { let v = vars(2)?; Ty::Map(Box::new(v[0].clone()), Box::new(v[1].clone())) } "str" => Ty::Str, "f64" => Ty::F64, "bool" => Ty::Bool,
                    r if int_name(r).is_some() => Ty::Int(int_name(r).unwrap()),
                    r => match self.adt_ix.get(r) { Some(&i) => { let n = self.p.adts[i as usize].tps.len(); Ty::Adt(i, vars(n)?) } None => return err("unknown_type", f.sp, format!("no type is called `{r}`")) } }
            } else { self.ty(&p.ty)? };
            if ps.iter().any(|x: &(String, Ty, bool)| x.0 == p.name) { return err("duplicate", p.sp, format!("parameter `{}` appears twice", p.name)) }
            ps.push((p.name.clone(), t, p.mt));
        }
        let mut ret = match &f.ret { Some(t) => self.ty(t)?, None => Ty::Unit };
        if let Some(e) = &f.fails { let e = match e { Some(t) => self.ty(t)?, None => Ty::Adt(ERROR, vec![]) }; ret = Ty::Adt(RESULT, vec![ret, e]) }
        let mut needs = vec![];
        for (n, sp) in &f.needs { match self.svc_ix.get(n) { Some(&i) => needs.push(i), None => return errh("unknown_service", *sp, format!("no service is called `{n}`"), near(n, self.svc_ix.keys()).map_or("declare it with `service Name { fn op() }`".into(), |x| format!("did you mean `{x}`?"))) } }
        if let Some(s) = svc { needs.push(s) }
        Ok(Sig { name: match &f.recv { Some(r) => format!("{r}.{}", f.name), None => f.name.clone() }, tps: f.tps.iter().map(|x| x.1.clone()).collect(), ps, ret, needs, ext: f.body.is_none(), sp: f.sp })
    }
    fn ty(&mut self, t: &TyE) -> Res<Ty> {
        Ok(match &t.k {
            TyK::Unit => Ty::Unit,
            TyK::Opt(a) => Ty::Adt(OPTION, vec![self.ty(a)?]),
            TyK::Fn(a, r) => Ty::Fn(a.iter().map(|x| self.ty(x)).collect::<Res<_>>()?, Box::new(self.ty(r)?)),
            TyK::Name(n, a) => {
                let a: Vec<Ty> = a.iter().map(|x| self.ty(x)).collect::<Res<_>>()?;
                let argc = |k: usize| if a.len() == k { Ok(()) } else { errh("generics", t.sp, format!("`{n}` takes {k} type argument(s), here it has {}", a.len()), if k == 0 { format!("`{n}`") } else { format!("`{n}<{}>`", vec!["i64"; k].join(", ")) }) };
                if let Some(i) = self.tps.iter().position(|x| &x.0 == n) { argc(0)?; return Ok(Ty::Param(i as u32)) }
                match n.as_str() {
                    "bool" => { argc(0)?; Ty::Bool } "f64" => { argc(0)?; Ty::F64 } "str" => { argc(0)?; Ty::Str }
                    "List" => { argc(1)?; Ty::List(Box::new(a[0].clone())) }
                    "Map" => { argc(2)?; if !matches!(a[0], Ty::Str | Ty::Int(_) | Ty::Bool | Ty::Param(_)) { return err("map_key", t.sp, "a map key is a whole number, `str` or `bool`") } Ty::Map(Box::new(a[0].clone()), Box::new(a[1].clone())) }
                    _ => if let Some(k) = int_name(n) { argc(0)?; Ty::Int(k) } else if let Some(&i) = self.adt_ix.get(n) { argc(self.p.adts[i as usize].tps.len())?; Ty::Adt(i, a) } else {
                        let h = match n.as_str() { "int" | "Int" | "usize" | "number" => "whole numbers are `i64` (also i8, i16, i32, u8, u16, u32, u64)".into(), "float" | "double" | "f32" => "decimal numbers are `f64`".into(), "String" | "string" | "Str" => "text is `str`".into(), "Vec" | "Array" | "list" => "lists are `List<T>`".into(), "dict" | "HashMap" => "`Map<str, i64>`".into(), "void" | "Unit" => "leave the return type out".into(), "boolean" | "Bool" => "`bool`".into(),
                            _ => near(n, self.adt_ix.keys()).map_or("declare it with `struct` or `enum`".to_string(), |x| format!("did you mean `{x}`?")) };
                        return errh("unknown_type", t.sp, format!("no type is called `{n}`"), h);
                    }
                }
            }
        })
    }

    // ---- type helpers
    fn var(&mut self) -> Ty { self.sub.push(None); Ty::Var(self.sub.len() as u32 - 1) }
    fn zonk(&self, t: &Ty) -> Ty { t.map(&mut |t| if let Ty::Var(i) = t { self.sub[*i as usize].as_ref().map(|t| self.zonk(t)) } else { None }) }
    pub fn show(&self, t: &Ty) -> String {
        let l = |v: &[Ty]| v.iter().map(|t| self.show(t)).collect::<Vec<_>>().join(", ");
        match self.zonk(t) {
            Ty::Unit => "()".into(), Ty::Never => "never".into(), Ty::Bool => "bool".into(), Ty::Int(k) => k.name().into(), Ty::F64 => "f64".into(), Ty::Str => "str".into(), Ty::Err => "?".into(), Ty::Var(_) => "_".into(),
            Ty::List(a) => format!("List<{}>", self.show(&a)), Ty::Map(a, b) => format!("Map<{}, {}>", self.show(&a), self.show(&b)),
            Ty::Adt(OPTION, a) => format!("{}?", self.show(&a[0])),
            Ty::Adt(i, a) => { let n = &self.p.adts[i as usize].name; if a.is_empty() { n.clone() } else { format!("{n}<{}>", l(&a)) } }
            Ty::Fn(a, r) => format!("fn({}) -> {}", l(&a), self.show(&r)),
            Ty::Param(i) => self.tps.get(i as usize).map_or("T".into(), |x| x.0.clone()),
        }
    }
    fn unify(&mut self, a: &Ty, b: &Ty) -> bool {
        let (a, b) = (self.zonk(a), self.zonk(b));
        match (&a, &b) {
            (Ty::Err, _) | (_, Ty::Err) => true,
            (Ty::Var(i), Ty::Var(j)) if i == j => true,
            (Ty::Var(i), t) | (t, Ty::Var(i)) => {
                let mut occurs = false; t.map(&mut |x| { if x == &Ty::Var(*i) { occurs = true } None });
                if occurs { return false }
                self.sub[*i as usize] = Some(t.clone()); true
            }
            (Ty::List(x), Ty::List(y)) => self.unify(x, y),
            (Ty::Map(x, y), Ty::Map(p, q)) => self.unify(x, p) && self.unify(y, q),
            (Ty::Adt(i, x), Ty::Adt(j, y)) => i == j && x.iter().zip(y).all(|(x, y)| self.unify(x, y)),
            (Ty::Fn(x, r), Ty::Fn(y, s)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| self.unify(x, y)) && self.unify(r, s),
            _ => a == b,
        }
    }
    fn fit(&mut self, t: TE, want: &Ty, sp: Span) -> R {
        if t.ty == Ty::Never || self.unify(&t.ty, want) { return Ok(t) }
        let (g, w) = (self.zonk(&t.ty), self.zonk(want));
        let msg = format!("expected `{}`, found `{}`", self.show(&w), self.show(&g));
        let h = match (&g, &w) {
            (Ty::Int(_) | Ty::F64, Ty::Int(_) | Ty::F64) => format!("convert it: `{}(...)`", self.show(&w)),
            (_, Ty::Str) if !matches!(g, Ty::Adt(RESULT | OPTION, _)) => "turn it into text: `str(...)` or `\"{...}\"`".into(),
            (Ty::Str, Ty::Int(k)) => format!("read a number from text: `s.to_i64()` gives `i64?`, then `{}(...)`", k.name()),
            (Ty::Adt(OPTION, a), _) if self.unify(&a[0].clone(), &w) => "the value may be missing: give a default with `?? value`, or use `match`".into(),
            (Ty::Adt(RESULT, a), _) if self.unify(&a[0].clone(), &w) => "this can fail: pass the error up with `?`, or handle it with `catch e { ... }`".into(),
            (_, Ty::Adt(OPTION, a)) if self.unify(&g, &a[0].clone()) => "wrap it: `Some(...)`".into(),
            _ => return err("type", sp, msg),
        };
        errh("type", sp, msg, h)
    }
    fn bound(&mut self, t: &Ty, b: &str, sp: Span) -> Res<()> {
        let t = self.zonk(t);
        if let Ty::Param(i) = t { let have = self.tps[i as usize].1.clone().unwrap_or_default(); if have == b || b == "Ord" && (have == "Num" || have == "Int") || b == "Num" && have == "Int" { return Ok(()) } let n = &self.tps[i as usize].0; return errh("bound", sp, format!("`{n}` may be any type here"), format!("limit it: `<{n}: {b}>`")) }
        let ok = match b { "Ord" => matches!(t, Ty::Int(_) | Ty::F64 | Ty::Str), "Num" => matches!(t, Ty::Int(_) | Ty::F64), "Int" => matches!(t, Ty::Int(_)), _ => return errh("bound", sp, format!("no bound is called `{b}`"), "bounds are `Ord`, `Num` and `Int`") };
        if ok || matches!(t, Ty::Err | Ty::Never) { Ok(()) } else { let s = self.show(&t); errh("bound", sp, format!("`{s}` cannot be used here"), match b { "Ord" => "only numbers and text have an order; compare a field instead", _ => "a number is needed" }) }
    }
    fn has_fn(&self, t: &Ty) -> bool { let mut f = false; self.zonk(t).map(&mut |x| { if matches!(x, Ty::Fn(..)) { f = true } if let Ty::Adt(i, _) = x { if self.p.adts[*i as usize].vars.iter().any(|v| v.1.iter().any(|a| matches!(a.1, Ty::Fn(..)))) { f = true } } None }); f }

    // ---- names
    fn fx(&mut self) -> &mut Fx { self.fx.last_mut().unwrap() }
    fn local(&mut self, t: Ty) -> usize { let f = self.fx(); f.locals.push(t); f.locals.len() - 1 }
    fn bind(&mut self, n: &str, t: Ty, m: bool) -> usize { let i = self.local(t); if n != "_" { self.fx().scopes.last_mut().unwrap().push((n.into(), i, m)) } i }
    fn find(&mut self, n: &str) -> Option<(usize, bool, Ty)> { self.find_at(n, self.fx.len() - 1) }
    fn find_at(&mut self, n: &str, d: usize) -> Option<(usize, bool, Ty)> {
        if let Some((_, i, m)) = self.fx[d].scopes.iter().rev().flat_map(|s| s.iter().rev()).find(|x| x.0 == n) { return Some((*i, *m, self.fx[d].locals[*i].clone())) }
        if !self.fx[d].lambda || d == 0 { return None }
        let (o, _, t) = self.find_at(n, d - 1)?;
        let f = &mut self.fx[d]; f.locals.push(t.clone()); let i = f.locals.len() - 1; f.caps.push((o, i)); f.scopes[0].push((n.into(), i, false));
        Some((i, false, t))
    }
    fn constant(&mut self, n: &str, sp: Span) -> Res<Option<TE>> {
        match self.const_te.get(n) { Some(Some(t)) => return Ok(Some(t.clone())), Some(None) => return err("const", sp, format!("`{n}` depends on itself")), None => {} }
        let Some((ty, val, _)) = self.consts.get(n).cloned() else { return Ok(None) };
        self.const_te.insert(n.into(), None);
        let want = match &ty { Some(t) => Some(self.ty(t)?), None => None };
        self.fx.push(Fx { locals: vec![], scopes: vec![vec![]], ret: Ty::Unit, loops: 0, caps: vec![], lambda: false, provide: 0, used: BTreeMap::new() });
        let r = self.expr(&val, want.as_ref()).and_then(|t| match &want { Some(w) => self.fit(t, w, val.sp), None => Ok(t) });
        let f = self.fx.pop().unwrap(); let mut t = r?;
        if !f.used.is_empty() || !f.locals.is_empty() { return errh("const", val.sp, "a constant is a plain value", "compute it in a function instead") }
        let mut z = Zonk { c: self, bad: None }; z.te(&mut t);
        self.const_te.insert(n.into(), Some(t.clone())); Ok(Some(t))
    }

    // ---- blocks and statements
    fn block(&mut self, b: &Block, want: Option<&Ty>) -> R {
        self.fx().scopes.push(vec![]);
        let r = self.block_in(b, want);
        self.fx().scopes.pop(); r
    }
    fn block_in(&mut self, b: &Block, want: Option<&Ty>) -> R {
        let (mut st, mut never) = (vec![], false);
        for s in &b.st {
            if never { let r = err::<()>("unreachable", s.sp, "this can never run"); self.e(r); break }
            match self.stmt(s) { Ok(t) => { if let TS::Expr(x) = &t { never |= x.ty == Ty::Never } st.push(t) } Err(d) => { if let SK::Let { name, mt, ty, .. } = &s.k { let t = ty.as_ref().and_then(|t| self.ty(t).ok()).unwrap_or(Ty::Err); self.bind(name, t, *mt); } self.e::<()>(Err(d)); } }
        }
        let last = match &b.last { Some(e) => { let t = self.expr(e, want)?; Some(Box::new(t)) } None => None };
        let ty = if never { Ty::Never } else { last.as_ref().map_or(Ty::Unit, |t| t.ty.clone()) };
        Ok(te(TK::Block(st, last), ty, b.end))
    }
    fn unhandled(&self, t: &TE) -> Res<()> { if matches!(self.zonk(&t.ty), Ty::Adt(RESULT, _)) { errh("unhandled_error", t.sp, "this can fail and the error is ignored", "pass it up with `?`, or handle it with `catch e { ... }`") } else { Ok(()) } }
    fn to_unit(&mut self, t: TE) -> R { if matches!(t.ty, Ty::Unit | Ty::Never) { return Ok(t) } self.unhandled(&t)?; let sp = t.sp; Ok(te(TK::Discard(Box::new(t)), Ty::Unit, sp)) }
    fn stmt(&mut self, s: &Stmt) -> Res<TS> {
        Ok(match &s.k {
            SK::Let { name, mt, ty, val } => {
                let w = match ty { Some(t) => Some(self.ty(t)?), None => None };
                let v = self.expr(val, w.as_ref())?;
                let v = match &w { Some(w) => self.fit(v, w, val.sp)?, None => v };
                let t = w.unwrap_or_else(|| v.ty.clone());
                if t == Ty::Unit && name != "_" { return err("type", val.sp, "this gives no value") }
                TS::Let(self.bind(name, t, *mt), v)
            }
            SK::Expr(e) => { let w = matches!(e.k, EK::If(..) | EK::Match(..) | EK::Block(_)).then_some(Ty::Unit); let t = self.expr(e, w.as_ref())?;
                if matches!(e.k, EK::Bin(Op::Eq, ..)) { return errh("unused", e.sp, "this comparison does nothing", "set a value with `=`, or check it with `assert`") }
                TS::Expr(self.to_unit(t)?) }
            SK::Assert(e) => { let t = self.expr(e, Some(&Ty::Bool))?; TS::Assert(self.fit(t, &Ty::Bool, e.sp)?, String::new()) }
            SK::While(c, b) => { let t = self.expr(c, Some(&Ty::Bool))?; let c = self.fit(t, &Ty::Bool, c.sp)?; TS::While(c, self.body(b)?) }
            SK::WhileLet(p, e, b) => {
                let brk = Expr { k: EK::Break, sp: s.sp };
                let m = Expr { sp: s.sp, k: EK::Match(Box::new(e.clone()), vec![Arm { pats: vec![p.clone()], guard: None, body: Expr { k: EK::Block(b.clone()), sp: s.sp } }, Arm { pats: vec![Pat { k: PK::Any, sp: s.sp }], guard: None, body: brk }]) };
                let b = Block { st: vec![Stmt { k: SK::Expr(m), sp: s.sp }], last: None, end: s.sp };
                TS::While(te(TK::Bool(true), Ty::Bool, s.sp), self.body(&b)?)
            }
            SK::For(n, a, Some((b, inc)), body) => {
                let (lo, hi) = self.pair(a, b, None)?; let t = lo.ty.clone(); self.obl.push((t.clone(), "Int".into(), a.sp));
                self.fx().scopes.push(vec![]); let var = self.bind(n, t, false); let b = self.body(body); self.fx().scopes.pop();
                TS::Range { var, lo, hi, inc: *inc, body: b? }
            }
            SK::For(n, a, None, body) => {
                let list = self.expr(a, None)?;
                let t = match self.zonk(&list.ty) { Ty::List(t) => *t, Ty::Err => Ty::Err, t => { let s = self.show(&t); return errh("type", a.sp, format!("`for` goes through a list, this is `{s}`"), match t { Ty::Map(..) => "`for k in m.keys() { }`", Ty::Str => "`for c in s.chars() { }`", Ty::Int(_) => "`for i in 0..n { }`", _ => "`for x in list { }`" }) } };
                self.fx().scopes.push(vec![]); let var = self.bind(n, t, false); let b = self.body(body); self.fx().scopes.pop();
                TS::Each { var, list, body: b? }
            }
            SK::Set { place, op, val } => {
                // `page.title = "x"` on a value of the browser
                if let (EK::Field(b, _) | EK::Index(b, _), Some(js)) = (&place.k, self.adt_ix.get("Js").copied()) { if self.maybe_js(b, js) { let x = self.expr(b, None)?; if self.zonk(&x.ty) == Ty::Adt(js, vec![]) {
                    if op.is_some() { return errh("type", s.sp, "a value of the browser is changed as a whole", "`x.count = x.count.as_int() + 1`") }
                    let name = match &place.k { EK::Index(_, i) => (**i).clone(), EK::Field(_, f) => Expr { k: EK::Str(vec![SPart::Lit(f.clone())]), sp: place.sp }, _ => unreachable!() };
                    let id = self.fn_ix["Js.assign"]; let a = [Arg { name: None, mt: false, e: js_of(&name) }, Arg { name: None, mt: false, e: js_of(val) }]; let e = self.call(id, Some((b, x)), &a, None, s.sp)?; return Ok(TS::Expr(e))
                } } }
                let p = self.place(place, "change")?;
                let v = self.expr(val, Some(&p.ty))?;
                let v = self.fit(v, &p.ty, val.sp)?;
                if op.is_some() && !(*op == Some(Op::Add) && self.zonk(&p.ty) == Ty::Str) { self.obl.push((p.ty.clone(), "Num".into(), place.sp)) }
                if self.fx().provide > 0 && self.has_fn(&p.ty) { return err("escape", s.sp, "a function made inside `provide` cannot be kept outside it") }
                TS::Set(p, *op, v, s.sp)
            }
        })
    }
    fn body(&mut self, b: &Block) -> R { self.fx().loops += 1; let r = self.block(b, Some(&Ty::Unit)); self.fx().loops -= 1; let r = r?; self.to_unit(r) }
    fn place(&mut self, e: &Expr, what: &str) -> Res<Place> {
        match &e.k {
            EK::Name(n) => match self.find(n) {
                Some((l, true, ty)) => Ok(Place { local: l, steps: vec![], ty }),
                Some((l, false, _)) => { let cap = self.fx().caps.iter().any(|c| c.1 == l);
                    if cap { errh("immutable", e.sp, format!("`{n}` belongs to the surrounding function; a `|...|` function has its own copy"), "return the new value, or use a `for` loop") }
                    else { errh("immutable", e.sp, format!("`{n}` cannot change"), if n == "self" { "write `mut self`".into() } else { format!("declare it with `var {n}` (a parameter: `mut {n}`)") }) } }
                None if self.consts.contains_key(n) => err("immutable", e.sp, format!("`{n}` is a constant")),
                None => self.unknown(n, e.sp),
            },
            EK::Field(b, f) => { let mut p = self.place(b, what)?; let (i, t) = self.field(&p.ty.clone(), f, e.sp)?; p.steps.push(Step::Field(i)); p.ty = t; Ok(p) }
            EK::Index(b, i) => {
                let mut p = self.place(b, what)?;
                match self.zonk(&p.ty) {
                    Ty::List(t) => { let i = self.index(i)?; p.steps.push(Step::Idx(i, (*t).clone())); p.ty = *t }
                    Ty::Map(k, v) => { let sp = i.sp; let i = self.expr(i, Some(&k))?; p.steps.push(Step::Key(self.fit(i, &k, sp)?)); p.ty = *v }
                    t => { let s = self.show(&t); return err("type", e.sp, format!("`{s}` has no elements to {what}")) }
                }
                Ok(p)
            }
            _ => errh("immutable", e.sp, format!("only a name, a field or an element can {what}"), "keep the value first: `var x = ...`"),
        }
    }
    fn index(&mut self, i: &Expr) -> R { let t = self.expr(i, Some(&I64))?; self.fit(t, &I64, i.sp) }
    fn field(&mut self, t: &Ty, f: &str, sp: Span) -> Res<(usize, Ty)> {
        let t = self.zonk(t);
        if f.len() > 1 && f.ends_with('_') && !self.inner { return errh("private", sp, format!("`{f}` is private to the library"), "names that end with `_` are not for use from outside") }
        if let Ty::Adt(i, a) = &t { let d = &self.p.adts[*i as usize]; if d.is_struct { if let Some(k) = d.vars[0].1.iter().position(|x| x.0 == f) { self.opens(*i, sp)?; return Ok((k, d.vars[0].1[k].1.subst(a))) }
            let h = near(f, d.vars[0].1.iter().map(|x| &x.0)).map_or_else(|| format!("it has: {}", d.vars[0].1.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", ")), |x| format!("did you mean `{x}`?"));
            return errh("unknown_field", sp, format!("`{}` has no field `{f}`", d.name), h) } }
        if t == Ty::Err { return Ok((0, Ty::Err)) }
        let s = self.show(&t);
        if self.method(&t, f).is_some() { return errh("unknown_field", sp, format!("`{f}` is a method"), format!("call it: `.{f}()`")) }
        err("unknown_field", sp, format!("`{s}` has no field `{f}`"))
    }
    fn unknown<T>(&mut self, n: &str, sp: Span) -> Res<T> {
        let h = match n { "println" | "printf" | "console" | "puts" => "print a line with `print(\"...\")`".into(), "len" => "`x.len()`".into(), "this" => "`self`".into(), "Vec" | "vec" => "`[1, 2, 3]`".into(), _ => {
            let all: Vec<String> = self.fx.iter().flat_map(|f| f.scopes.iter().flatten().map(|x| x.0.clone())).chain(self.fn_ix.keys().cloned()).chain(self.consts.keys().cloned()).chain(self.var_ix.keys().cloned()).chain(self.svc_ix.keys().cloned()).collect();
            match near(n, all.iter()) { Some(x) => format!("did you mean `{x}`?"), None => return err("unknown_name", sp, format!("nothing is called `{n}`")) } } };
        errh("unknown_name", sp, format!("nothing is called `{n}`"), h)
    }

    // ---- expressions
    fn pair(&mut self, a: &Expr, b: &Expr, want: Option<&Ty>) -> Res<(TE, TE)> {
        let (x, y) = if is_lit(a) && !is_lit(b) { let y = self.expr(b, want)?; let x = self.expr(a, Some(&y.ty.clone()))?; (x, y) } else {
            let x = self.expr(a, want)?;
            // `1 / 2.0`: a whole literal next to a decimal one is decimal
            if is_lit(a) && matches!(self.zonk(&x.ty), Ty::Int(_)) { let y = self.expr(b, None)?; if y.ty == Ty::F64 { (self.expr(a, Some(&Ty::F64))?, y) } else { let y = self.expr(b, Some(&x.ty.clone()))?; (x, y) } } else { let y = self.expr(b, Some(&x.ty.clone()))?; (x, y) } };
        let y = self.fit(y, &x.ty.clone(), b.sp)?; Ok((x, y))
    }
    fn wake(&mut self, id: u32) { if let Some(f) = self.lazy.remove(&id) { self.queue.insert(0, (id, f, false)) } }
    fn is_js(&self, x: &TE) -> bool { self.adt_ix.get("Js").is_some_and(|js| self.zonk(&x.ty) == Ty::Adt(*js, vec![])) }
    /// A quick look at the name in front, so that ordinary places are not checked twice.
    fn maybe_js(&mut self, e: &Expr, js: u32) -> bool { match &e.k { EK::Name(n) => match self.find(n) { Some(v) => match self.zonk(&v.2) { Ty::Adt(i, _) => i == js || self.p.adts[i as usize].is_struct, Ty::List(_) | Ty::Map(..) => true, _ => false }, None => false }, EK::Field(b, _) | EK::Index(b, _) => self.maybe_js(b, js), EK::Method(..) | EK::Call(..) | EK::Try(_) => true, _ => false } }
    fn uses(&mut self, n: &[u32], sp: Span) { for s in n { self.fx().used.entry(*s).or_insert(sp); } }
    fn method(&self, t: &Ty, n: &str) -> Option<u32> {
        let h = match t { Ty::List(_) => "List", Ty::Map(..) => "Map", Ty::Str => "str", Ty::F64 => "f64", Ty::Bool => "bool", Ty::Int(k) => k.name(), Ty::Adt(i, _) => &self.p.adts[*i as usize].name, _ => return None };
        self.fn_ix.get(&format!("{h}.{n}")).copied()
    }
    fn expr(&mut self, e: &Expr, want: Option<&Ty>) -> R {
        let sp = e.sp;
        let want = want.map(|t| self.zonk(t)); let want = want.as_ref();
        Ok(match &e.k {
            EK::Unit => te(TK::Unit, Ty::Unit, sp),
            EK::Int(v) => match want { Some(Ty::F64) => te(TK::Float(*v as f64), Ty::F64, sp), _ => { let k = if let Some(Ty::Int(k)) = want { *k } else { IK::I64 }; self.num(*v as i128, k, sp)? } },
            EK::Float(v) => te(TK::Float(*v), Ty::F64, sp),
            EK::Bool(v) => te(TK::Bool(*v), Ty::Bool, sp),
            EK::Str(ps) => {
                let mut v = vec![];
                for p in ps { v.push(match p { SPart::Lit(s) => te(TK::Str(s.clone()), Ty::Str, sp), SPart::Ex(x) => { let t = self.expr(x, None)?; self.unhandled(&t)?; if t.ty == Ty::Unit { return err("type", x.sp, "this gives no value") } t } }) }
                if v.len() == 1 && matches!(v[0].k, TK::Str(_)) { v.pop().unwrap() } else { te(TK::Concat(v), Ty::Str, sp) }
            }
            EK::Name(n) => {
                if let Some((i, _, t)) = self.find(n) { return Ok(te(TK::Local(i), t, sp)) }
                if let Some(t) = self.constant(n, sp)? { return Ok(t) }
                if let Some(&f) = self.fn_ix.get(n) {
                    if self.rules.hidden.contains(n) && self.home(sp) != home_of(n) { return err("private", sp, format!("`{n}` belongs to the inside of its package")) }
                    // as a value it could be called where nobody looks at the limits any more
                    if let Some(l) = self.rules.limits.get(self.home(sp)) { let s = &self.p.fns[f as usize].sig; if let Some(x) = s.needs.iter().map(|s| &self.p.svcs[*s as usize].name).find(|n| l.iter().any(|l| l.0 == **n)) { return errh("limited", sp, format!("this package may use `{x}` only in part, so `{n}` cannot be handed on as a value"), format!("write the call: `|x| {n}(x)`")) } }
                    self.wake(f);
                    let s = self.p.fns[f as usize].sig.clone(); let ta = self.fresh(&s, sp); self.uses(&s.needs, sp);
                    if s.ps.iter().any(|p| p.2) { return err("type", sp, "a function with `mut` parameters cannot be used as a value") }
                    let t = Ty::Fn(s.ps.iter().map(|p| p.1.subst(&ta)).collect(), Box::new(s.ret.subst(&ta))); return Ok(te(TK::FnRef(f, ta), t, sp));
                }
                if self.var_ix.contains_key(n) { return self.variant(None, n, &[], want, sp) }
                return self.unknown(n, sp);
            }
            EK::Dot(n) => return self.variant(None, n, &[], want, sp),
            EK::List(v) => { let t = if let Some(Ty::List(t)) = want { (**t).clone() } else { self.var() }; let mut o = vec![]; for x in v { let y = self.expr(x, Some(&t))?; o.push(self.fit(y, &t, x.sp)?) } te(TK::List(o), Ty::List(Box::new(t)), sp) }
            EK::Map(v) => {
                let (k, t) = if let Some(Ty::Map(k, t)) = want { ((**k).clone(), (**t).clone()) } else { (self.var(), self.var()) };
                let mut o = vec![]; for (a, b) in v { let x = self.expr(a, Some(&k))?; let x = self.fit(x, &k, a.sp)?; let y = self.expr(b, Some(&t))?; o.push((x, self.fit(y, &t, b.sp)?)) }
                if !matches!(self.zonk(&k), Ty::Str | Ty::Int(_) | Ty::Bool | Ty::Var(_) | Ty::Param(_)) { return err("map_key", sp, "a map key is a whole number, `str` or `bool`") }
                te(TK::Map(o), Ty::Map(Box::new(k), Box::new(t)), sp)
            }
            EK::Struct(n, fs, base) => {
                let Some(&id) = self.adt_ix.get(n) else { let h = near(n, self.adt_ix.keys()).map_or("declare it with `struct`".into(), |x| format!("did you mean `{x}`?")); return errh("unknown_type", sp, format!("no struct is called `{n}`"), h) };
                let d = self.p.adts[id as usize].clone(); self.opens(id, sp)?; if !d.is_struct { return err("type", sp, format!("`{n}` is an enum; pick a variant: `{n}.{}`", d.vars[0].0)) }
                let ta: Vec<Ty> = d.tps.iter().map(|_| self.var()).collect(); let t = Ty::Adt(id, ta.clone()); if let Some(w) = want { self.unify(&t, w); }
                let fd = &d.vars[0].1; let mut out: Vec<Option<TE>> = vec![None; fd.len()];
                for (f, x) in fs { let (i, ft) = self.field(&t, f, x.sp)?; if out[i].is_some() { return err("duplicate", x.sp, format!("field `{f}` is set twice")) } let y = self.expr(x, Some(&ft))?; out[i] = Some(self.fit(y, &ft, x.sp)?) }
                let mut first = None; // a base that is no plain name is counted out once, before the rest
                if let Some(b) = base {
                    let x = self.expr(b, Some(&t))?; let x = self.fit(x, &t, b.sp)?;
                    let x = if matches!(x.k, TK::Local(_)) { x } else { let i = self.local(t.clone()); first = Some(TS::Let(i, x)); te(TK::Local(i), t.clone(), b.sp) };
                    for (i, o) in out.iter_mut().enumerate() { if o.is_none() { *o = Some(te(TK::Field(Box::new(x.clone()), i), fd[i].1.subst(&ta), b.sp)) } }
                }
                let miss: Vec<_> = out.iter().zip(fd).filter(|x| x.0.is_none()).map(|x| x.1.0.clone()).collect();
                if !miss.is_empty() { return errh("missing_field", sp, format!("`{n}` also needs: {}", miss.join(", ")), "every field gets a value") }
                let new = te(TK::New(id, 0, out.into_iter().flatten().collect()), t.clone(), sp); match first { Some(l) => te(TK::Block(vec![l], Some(Box::new(new))), t, sp), None => new }
            }
            EK::Field(b, f) => {
                if let EK::Name(n) = &b.k { let m = format!("{n}.{f}"); if self.find(n).is_none() && self.fn_ix.contains_key(&m) { return self.expr(&Expr { k: EK::Name(m), sp }, want) } }
                if let EK::Name(n) = &b.k { if self.find(n).is_none() && self.adt_ix.contains_key(n) { return self.variant(Some(n), f, &[], want, sp) } }
                let x = self.expr(b, None)?;
                if self.is_js(&x) && !f.ends_with('_') { let a = [Arg { name: None, mt: false, e: js_of(&Expr { k: EK::Str(vec![SPart::Lit(f.clone())]), sp }) }]; let id = self.fn_ix["Js.field"]; return self.call(id, Some((b, x)), &a, None, sp) }
                let (i, t) = self.field(&x.ty.clone(), f, sp)?; te(TK::Field(Box::new(x), i), t, sp)
            }
            EK::Index(b, i) => {
                let x = self.expr(b, None)?;
                if self.is_js(&x) { let a = [Arg { name: None, mt: false, e: js_of(i) }]; let id = self.fn_ix["Js.field"]; return self.call(id, Some((b, x)), &a, None, sp) }
                match self.zonk(&x.ty) {
                    Ty::List(t) => { let i = self.index(i)?; te(TK::Index(Box::new(x), Box::new(i)), *t, sp) }
                    Ty::Map(k, v) => { let y = self.expr(i, Some(&k))?; let y = self.fit(y, &k, i.sp)?; te(TK::Index(Box::new(x), Box::new(y)), *v, sp) }
                    Ty::Str => return errh("type", sp, "text has no `[ ]`", "`s.slice(0, 3)` takes characters, `s.chars()` gives a list"),
                    t => { let s = self.show(&t); return err("type", sp, format!("`{s}` has no elements")) }
                }
            }
            EK::Neg(a) => {
                if let EK::Int(v) = a.k { return if want == Some(&Ty::F64) { Ok(te(TK::Float(-(v as f64)), Ty::F64, sp)) } else { self.num(-(v as i128), if let Some(Ty::Int(k)) = want { *k } else { IK::I64 }, sp) } }
                let x = self.expr(a, want)?; if let TK::Float(f) = x.k { return Ok(te(TK::Float(-f), Ty::F64, sp)) }
                self.obl.push((x.ty.clone(), "Num".into(), sp)); let t = x.ty.clone(); te(TK::Neg(Box::new(x)), t, sp)
            }
            EK::Not(a) => { let x = self.expr(a, Some(&Ty::Bool))?; te(TK::Not(Box::new(self.fit(x, &Ty::Bool, a.sp)?)), Ty::Bool, sp) }
            EK::Bin(op @ (Op::And | Op::Or), a, b) => { let x = self.expr(a, Some(&Ty::Bool))?; let x = self.fit(x, &Ty::Bool, a.sp)?; let y = self.expr(b, Some(&Ty::Bool))?; te(TK::Bin(*op, Box::new(x), Box::new(self.fit(y, &Ty::Bool, b.sp)?)), Ty::Bool, sp) }
            EK::Bin(op, a, b) => {
                let arith = matches!(op, Op::Add | Op::Sub | Op::Mul | Op::Div | Op::Rem);
                let (x, y) = self.pair(a, b, if arith { want } else { None })?; let t = self.zonk(&x.ty);
                if arith {
                    if *op == Op::Add && matches!(t, Ty::Str) {} else if *op == Op::Add && matches!(t, Ty::List(_)) { return errh("type", sp, "lists are not joined with `+`", "`a.concat(b)`") } else { self.obl.push((t.clone(), "Num".into(), sp)) }
                    if let (TK::Int(p), TK::Int(q), Ty::Int(k)) = (&x.k, &y.k, &t) {
                        let (p, q) = (k.wide(*p), k.wide(*q)); if q == 0 && matches!(op, Op::Div | Op::Rem) { return err("division_by_zero", sp, "this divides by zero") }
                        return self.num(match op { Op::Add => p + q, Op::Sub => p - q, Op::Mul => p.saturating_mul(q), Op::Div => p / q, _ => p % q }, *k, sp);
                    }
                    if matches!((op, &y.k), (Op::Div | Op::Rem, TK::Int(0))) { return err("division_by_zero", b.sp, "this divides by zero") }
                } else if matches!(op, Op::Eq | Op::Ne) { if self.has_fn(&t) { return err("type", sp, "functions cannot be compared") } if t == Ty::Unit { return err("type", sp, "there is no value to compare") } } else { self.obl.push((t.clone(), "Ord".into(), sp)) }
                te(TK::Bin(*op, Box::new(x), Box::new(y)), if arith { t } else { Ty::Bool }, sp)
            }
            EK::If(c, a, b) => {
                let c = { let t = self.expr(c, Some(&Ty::Bool))?; self.fit(t, &Ty::Bool, c.sp)? };
                match b {
                    None => { let a = self.expr(a, Some(&Ty::Unit))?; te(TK::If(Box::new(c), Box::new(self.to_unit(a)?), None), Ty::Unit, sp) }
                    Some(b) => {
                        let mut x = self.expr(a, want)?; let mut y = self.expr(b, Some(want.unwrap_or(&x.ty.clone())))?;
                        if want == Some(&Ty::Unit) { x = self.to_unit(x)?; y = self.to_unit(y)? }
                        let t = if x.ty == Ty::Never { y.ty.clone() } else { let t = x.ty.clone(); let s = Self::tail(b); y = self.fit(y, &t, s)?; t };
                        te(TK::If(Box::new(c), Box::new(x), Some(Box::new(y))), t, sp)
                    }
                }
            }
            EK::Block(b) => { let mut t = self.block(b, want)?; if want == Some(&Ty::Unit) { t = self.to_unit(t)? } t }
            EK::Match(s, arms) => return self.do_match(s, arms, want, sp),
            EK::Lambda(ps, b) => {
                let (wp, wr) = if let Some(Ty::Fn(a, r)) = want { if a.len() != ps.len() { return err("type", sp, format!("this function gets {} value(s), {} expected", ps.len(), a.len())) } (Some(a.clone()), Some((**r).clone())) } else { (None, None) };
                let mut pt = vec![]; for (i, (_, t)) in ps.iter().enumerate() { let x = match t { Some(t) => { let t = self.ty(t)?; if let Some(w) = &wp { if !self.unify(&t, &w[i]) { let s = self.show(&w[i]); return err("type", sp, format!("parameter {} should be `{s}`", i + 1)) } } t } None => match &wp { Some(w) => w[i].clone(), None => self.var() } }; pt.push(x) }
                let ret = wr.unwrap_or_else(|| self.var());
                let prov = self.fx().provide;
                self.fx.push(Fx { locals: vec![], scopes: vec![vec![]], ret: ret.clone(), loops: 0, caps: vec![], lambda: true, provide: prov, used: BTreeMap::new() });
                let pl: Vec<usize> = ps.iter().zip(&pt).map(|((n, _), t)| self.bind(n, t.clone(), false)).collect();
                let fails = matches!(self.zonk(&ret), Ty::Adt(RESULT, _));
                let inner = match self.zonk(&ret) { Ty::Adt(RESULT, a) => a[0].clone(), t => t };
                let r = self.expr(b, Some(&inner)).and_then(|t| { let t = if inner == Ty::Unit && !matches!(self.zonk(&t.ty), Ty::Adt(RESULT, _)) { self.to_unit(t)? } else { t }; self.finish(t, &ret, fails, b.sp) });
                let f = self.fx.pop().unwrap(); let body = r?;
                for (s, p) in f.used { self.fx().used.entry(s).or_insert(p); }
                te(TK::Lambda(Box::new(Lam { ps: pl, caps: f.caps, locals: f.locals, body })), Ty::Fn(pt, Box::new(ret)), sp)
            }
            EK::Try(a) => {
                let x = self.expr(a, None)?;
                let ret = { let r = self.fx().ret.clone(); self.zonk(&r) };
                match (self.zonk(&x.ty), &ret) {
                    (Ty::Adt(RESULT, v), Ty::Adt(RESULT, r)) => {
                        let (vl, el) = (self.local(v[0].clone()), self.local(v[1].clone()));
                        let mut ev = te(TK::Local(el), v[1].clone(), sp);
                        if !self.unify(&v[1], &r[1]) {
                            if self.zonk(&r[1]) != Ty::Adt(ERROR, vec![]) { let (p, q) = (self.show(&v[1]), self.show(&r[1])); return errh("type", sp, format!("this fails with `{p}`, the function fails with `{q}`"), "turn it into the right error: `catch e { fail ... }`") }
                            ev = te(TK::New(ERROR, 0, vec![te(TK::Concat(vec![ev]), Ty::Str, sp)]), Ty::Adt(ERROR, vec![]), sp);
                        }
                        let bad = te(TK::Return(Some(Box::new(te(TK::New(RESULT, 1, vec![ev]), ret.clone(), sp)))), Ty::Never, sp);
                        te(TK::Match(Box::new(x), vec![TArm { pats: vec![TPat::Var(RESULT, 0, vec![TPat::Bind(vl)])], guard: None, body: te(TK::Local(vl), v[0].clone(), sp) }, TArm { pats: vec![TPat::Var(RESULT, 1, vec![TPat::Bind(el)])], guard: None, body: bad }]), v[0].clone(), sp)
                    }
                    (Ty::Adt(OPTION, v), Ty::Adt(OPTION, _)) => {
                        let vl = self.local(v[0].clone()); let bad = te(TK::Return(Some(Box::new(te(TK::New(OPTION, 0, vec![]), ret.clone(), sp)))), Ty::Never, sp);
                        te(TK::Match(Box::new(x), vec![TArm { pats: vec![TPat::Var(OPTION, 1, vec![TPat::Bind(vl)])], guard: None, body: te(TK::Local(vl), v[0].clone(), sp) }, TArm { pats: vec![TPat::Any], guard: None, body: bad }]), v[0].clone(), sp)
                    }
                    (Ty::Adt(RESULT, _), _) => return errh("unhandled_error", sp, "`?` passes the error up, but this function does not say that it fails", "add `fails` after the return type, or handle it with `catch e { ... }`"),
                    (Ty::Adt(OPTION, _), _) => return errh("type", sp, "`?` on a value that may be missing works only in a function that returns `T?`", "give a default: `?? value`; or fail: `?? fail Error { message: \"...\" }`"),
                    (Ty::Err, _) => te(TK::Unit, Ty::Err, sp),
                    (t, _) => { let s = self.show(&t); return err("type", sp, format!("`?` is for values that can fail or be missing, this is `{s}`")) }
                }
            }
            EK::Or(a, b) => {
                let x = self.expr(a, None)?; let (ad, ok, t) = match self.zonk(&x.ty) { Ty::Adt(OPTION, v) => (OPTION, 1, v[0].clone()), Ty::Adt(RESULT, v) => (RESULT, 0, v[0].clone()), Ty::Err => return Ok(te(TK::Unit, Ty::Err, sp)), t => { let s = self.show(&t); return err("type", a.sp, format!("`??` gives a default for a missing value, but this is always there: `{s}`")) } };
                let y = self.expr(b, Some(&t))?; let y = self.fit(y, &t, b.sp)?;
                // `m.get(k) ?? 0`: a number that is there at once needs no `Some` around it
                if matches!(self.zonk(&t), Ty::Int(_) | Ty::F64 | Ty::Bool) && matches!(y.k, TK::Int(_) | TK::Float(_) | TK::Bool(_)) && matches!(&x.k, TK::Call(f, ..) if self.p.fns[*f as usize].sig.name == "Map.get") && let Some(f) = self.p.fns.iter().position(|f| f.sig.name == "Map.get_or_") {
                    self.wake(f as u32); if let TK::Call(_, ta, mut a) = x.k { a.push(TArg::Val(y)); return Ok(te(TK::Call(f as u32, ta, a), t, sp)) } unreachable!()
                }
                let l = self.local(t.clone());
                te(TK::Match(Box::new(x), vec![TArm { pats: vec![TPat::Var(ad, ok, vec![TPat::Bind(l)])], guard: None, body: te(TK::Local(l), t.clone(), sp) }, TArm { pats: vec![TPat::Any], guard: None, body: y }]), t, sp)
            }
            EK::Catch(a, n, b) => {
                let x = self.expr(a, None)?; let Ty::Adt(RESULT, v) = self.zonk(&x.ty) else { if x.ty == Ty::Err { return Ok(x) } let s = self.show(&x.ty); return err("type", a.sp, format!("`catch` handles errors, but `{s}` cannot fail")) };
                let l = self.local(v[0].clone()); self.fx().scopes.push(vec![]); let el = self.bind(n, v[1].clone(), false); let y = self.expr(b, Some(&v[0])); self.fx().scopes.pop(); let mut y = y?;
                if self.zonk(&v[0]) == Ty::Unit { y = self.to_unit(y)? } let y = self.fit(y, &v[0], Self::tail(b))?;
                te(TK::Match(Box::new(x), vec![TArm { pats: vec![TPat::Var(RESULT, 0, vec![TPat::Bind(l)])], guard: None, body: te(TK::Local(l), v[0].clone(), sp) }, TArm { pats: vec![TPat::Var(RESULT, 1, vec![TPat::Bind(el)])], guard: None, body: y }]), v[0].clone(), sp)
            }
            EK::Fail(a) => {
                let ret = { let r = self.fx().ret.clone(); self.zonk(&r) }; let Ty::Adt(RESULT, r) = &ret else { return errh("unhandled_error", sp, "this function does not say that it fails", "add `fails` after the return type") };
                let x = self.expr(a, Some(&r[1]))?;
                let x = if x.ty == Ty::Str && self.zonk(&r[1]) == Ty::Adt(ERROR, vec![]) { te(TK::New(ERROR, 0, vec![x]), Ty::Adt(ERROR, vec![]), sp) } else { self.fit(x, &r[1], a.sp)? };
                te(TK::Return(Some(Box::new(te(TK::New(RESULT, 1, vec![x]), ret.clone(), sp)))), Ty::Never, sp)
            }
            EK::Return(v) => {
                let ret = self.fx().ret.clone(); let fails = matches!(self.zonk(&ret), Ty::Adt(RESULT, _));
                let inner = match self.zonk(&ret) { Ty::Adt(RESULT, a) if fails => a[0].clone(), t => t };
                let (x, s) = match v { Some(v) => (self.expr(v, Some(&inner))?, v.sp), None => (te(TK::Unit, Ty::Unit, sp), sp) };
                te(TK::Return(Some(Box::new(self.finish(x, &ret, fails, s)?))), Ty::Never, sp)
            }
            EK::Break | EK::Continue => { if self.fx().loops == 0 { return err("syntax", sp, "this only works inside a loop") } te(if matches!(e.k, EK::Break) { TK::Break } else { TK::Continue }, Ty::Never, sp) }
            EK::Provide(n, ops, b) => {
                let Some(&sid) = self.svc_ix.get(n) else { return err("unknown_service", sp, format!("no service is called `{n}`")) };
                let d = self.p.svcs[sid as usize].clone(); let mut got: BTreeMap<u32, TE> = BTreeMap::new();
                for (o, x) in ops {
                    let Some(&id) = d.ops.iter().find(|i| self.p.ops[**i as usize].name == format!("{n}.{o}")) else { return errh("unknown_name", x.sp, format!("`{n}` has no operation `{o}`"), d.ops.iter().map(|i| self.p.ops[*i as usize].name.clone()).collect::<Vec<_>>().join(", ")) };
                    let s = &self.p.ops[id as usize]; let t = Ty::Fn(s.ps.iter().map(|p| p.1.clone()).collect(), Box::new(s.ret.clone())); let y = self.expr(x, Some(&t))?; got.insert(id, self.fit(y, &t, x.sp)?);
                }
                let miss: Vec<_> = d.ops.iter().filter(|i| !got.contains_key(i)).map(|i| self.p.ops[*i as usize].name.clone()).collect();
                if !d.builtin && !miss.is_empty() { return err("missing_field", sp, format!("`provide {n}` also needs: {}", miss.join(", "))) }
                let old = std::mem::take(&mut self.fx().used); self.fx().provide += 1; let r = self.block(b, want); let f = self.fx(); f.provide -= 1;
                let new = std::mem::replace(&mut f.used, old); for (s, p) in new { if s != sid { f.used.entry(s).or_insert(p); } }
                let r = r?; if self.has_fn(&r.ty) { return err("escape", sp, "a function made inside `provide` cannot leave it") }
                let t = r.ty.clone(); te(TK::Provide(d.ops.iter().map(|i| (*i, got.remove(i))).collect(), Box::new(r)), t, sp)
            }
            EK::Call(f, args) => {
                if let EK::Name(n) = &f.k { if self.find(n).is_none() {
                    if let Some(t) = match n.as_str() { "f64" => Some(Ty::F64), "str" => Some(Ty::Str), n => int_name(n).map(Ty::Int) } {
                        let [a] = args.as_slice() else { return err("type", sp, format!("`{n}(...)` takes one value")) };
                        let x = self.expr(&a.e, None)?; self.unhandled(&x)?;
                        if t == Ty::Str { return Ok(te(TK::Concat(vec![x]), Ty::Str, sp)) }
                        let g = self.zonk(&x.ty);
                        if let (TK::Int(v), Ty::Int(k), Ty::Int(to)) = (&x.k, &g, &t) { return self.num(k.wide(*v), *to, sp) }
                        if g == Ty::Str { return errh("type", a.e.sp, "text is not a number yet", "`s.to_i64()` or `s.to_f64()` give a value that may be missing") }
                        self.obl.push((g, "Num".into(), a.e.sp)); return Ok(te(TK::Conv(Box::new(x)), t, sp));
                    }
                    if self.var_ix.contains_key(n) { return self.variant(None, n, args, want, sp) }
                    if let Some(&id) = self.fn_ix.get(n) { return self.call(id, None, args, want, sp) }
                    if self.adt_ix.contains_key(n) { return errh("type", sp, format!("`{n}` is a struct"), format!("`{n} {{ field: value }}`")) }
                    if self.svc_ix.contains_key(n) { return err("type", sp, format!("call an operation of the service: `{n}.op()`")) }
                    return self.unknown(n, f.sp);
                } }
                if let EK::Dot(n) = &f.k { return self.variant(None, n, args, want, sp) }
                let x = self.expr(f, None)?; return self.callv(x, args, sp);
            }
            EK::Method(r, n, args) => {
                if let EK::Name(t) = &r.k { if self.find(t).is_none() && !self.consts.contains_key(t) {
                    if let (Some(&s), false) = (self.svc_ix.get(t), self.fn_ix.contains_key(&format!("{t}.{n}"))) {
                        let full = format!("{t}.{n}"); let Some(&op) = self.p.svcs[s as usize].ops.iter().find(|i| self.p.ops[**i as usize].name == full) else { let names: Vec<String> = self.p.svcs[s as usize].ops.iter().map(|i| self.p.ops[*i as usize].name.clone()).collect(); return errh("unknown_name", sp, format!("`{t}` has no operation `{n}`"), near(&full, names.iter()).map_or(names.join(", "), |x| format!("did you mean `{x}`?"))) };
                        let sig = self.p.ops[op as usize].clone(); self.uses(&[s], sp); let a = self.args(&sig, &[], 0, args, sp)?;
                        return Ok(te(TK::Op(op, a.into_iter().map(|a| if let TArg::Val(v) = a { v } else { unreachable!() }).collect()), sig.ret, sp));
                    }
                    if let Some(&id) = self.fn_ix.get(&format!("{t}.{n}")) { if self.p.fns[id as usize].sig.ps.first().is_none_or(|p| p.0 != "self") { return self.call(id, None, args, want, sp) } }
                    if self.adt_ix.contains_key(t) { return self.variant(Some(t), n, args, want, sp) }
                } }
                let x = self.expr(r, None)?; let t = self.zonk(&x.ty);
                if t == Ty::Err { return Ok(x) }
                // whatever the library itself does not know is asked of the browser
                if self.is_js(&x) && !n.ends_with('_') && self.method(&t, n).is_none_or(|id| self.p.fns[id as usize].sig.ps[0].0 != "self") {
                    let l = Arg { name: None, mt: false, e: Expr { k: EK::List(args.iter().map(|a| js_of(&a.e)).collect()), sp } };
                    if n == "new" { let id = self.fn_ix["Js.build"]; return self.call(id, Some((r, x)), &[l], None, sp) }
                    let id = self.fn_ix["Js.method"]; return self.call(id, Some((r, x)), &[Arg { name: None, mt: false, e: Expr { k: EK::Str(vec![SPart::Lit(n.clone())]), sp } }, l], None, sp)
                }
                if let Some(id) = self.method(&t, n) { return self.call(id, Some((r, x)), args, want, sp) }
                if let Ty::Adt(i, a) = &t { let d = &self.p.adts[*i as usize]; if d.is_struct { if let Some(k) = d.vars[0].1.iter().position(|f| &f.0 == n && matches!(f.1, Ty::Fn(..))) { let ft = d.vars[0].1[k].1.subst(a); return self.callv(te(TK::Field(Box::new(x), k), ft, sp), args, sp) } } }
                let s = self.show(&t); if matches!(t, Ty::Var(_)) { return errh("unknown_type", r.sp, "the type of this value is not known yet", "write it: `let x: List<i64> = []`") }
                let head = match &t { Ty::List(_) => "List".to_string(), Ty::Map(..) => "Map".into(), Ty::Adt(i, _) => self.p.adts[*i as usize].name.clone(), _ => s.clone() };
                let ms: Vec<String> = self.fn_ix.keys().filter_map(|k| k.strip_prefix(&format!("{head}.")).map(String::from)).collect();
                let h = match (n.as_str(), &t) { (_, Ty::Adt(RESULT, a)) if self.method(&a[0], n).is_some() => format!("this can fail: take the value first with `?`, `?? default` or `catch`: `(...)?.{n}(...)`"), (_, Ty::Adt(OPTION, a)) if self.method(&a[0], n).is_some() => format!("the value may be missing: `(... ?? default).{n}(...)`"), ("unwrap" | "expect", _) => "use `?? value`, `?` or `match`".into(), ("append" | "add", Ty::List(_)) => "`xs.push(x)`".into(), ("size" | "length" | "count", _) => "`.len()`".into(), ("toString" | "to_string", _) => "`str(x)`".into(), ("clone" | "copy", _) => "values are independent already: `let b = a`".into(), ("iter" | "collect", _) => "call `.map(...)` or `.filter(...)` directly on the list".into(),
                    _ => near(n, ms.iter()).map_or_else(|| { let mut m = ms.clone(); m.sort(); if m.is_empty() { format!("add it: `fn {head}.{n}(self) {{ }}`") } else { format!("it has: {}", m.join(", ")) } }, |x| format!("did you mean `{x}`?")) };
                return errh("unknown_method", sp, format!("`{s}` has no method `{n}`"), h);
            }
        })
    }
    fn tail(e: &Expr) -> Span { match &e.k { EK::Block(b) => b.last.as_ref().map_or(b.end, |x| Self::tail(x)), _ => e.sp } }
    fn num(&self, v: i128, k: IK, sp: Span) -> R { if k.fits(v) { Ok(te(TK::Int(v as i64), Ty::Int(k), sp)) } else { let (a, b) = k.range(); errh("number_range", sp, format!("{v} does not fit in `{}`", k.name()), format!("`{}` holds {a} to {b}", k.name())) } }
    fn fresh(&mut self, s: &Sig, sp: Span) -> Vec<Ty> { s.tps.iter().map(|b| { let v = self.var(); if let Some(b) = b { self.obl.push((v.clone(), b.clone(), sp)) } v }).collect() }
    fn callv(&mut self, f: TE, args: &[Arg], sp: Span) -> R {
        let (ps, r) = match self.zonk(&f.ty) { Ty::Fn(p, r) => (p, *r), Ty::Err => return Ok(te(TK::Unit, Ty::Err, sp)), Ty::Var(v) => { let p: Vec<Ty> = args.iter().map(|_| self.var()).collect(); let r = self.var(); self.sub[v as usize] = Some(Ty::Fn(p.clone(), Box::new(r.clone()))); (p, r) } t => { let s = self.show(&t); return err("type", f.sp, format!("`{s}` is not a function")) } };
        if ps.len() != args.len() { return err("arguments", sp, format!("this function takes {} value(s), here are {}", ps.len(), args.len())) }
        let mut v = vec![]; for (a, p) in args.iter().zip(&ps) { let x = self.expr(&a.e, Some(p))?; v.push(self.fit(x, p, a.e.sp)?) }
        Ok(te(TK::CallV(Box::new(f), v), r, sp))
    }
    fn args(&mut self, s: &Sig, ta: &[Ty], skip: usize, args: &[Arg], sp: Span) -> Res<Vec<TArg>> {
        let ps = &s.ps[skip..]; let sg = || format!("{}({})", s.name, ps.iter().map(|p| format!("{}{}: {}", if p.2 { "mut " } else { "" }, p.0, self.show(&p.1))).collect::<Vec<_>>().join(", "));
        // what a browser lets one leave out may be left out
        let some: Vec<Arg>; let args = if args.len() < ps.len() && s.name.starts_with("Web.") && args.iter().all(|a| a.name.is_none()) && ps[args.len()..].iter().all(|p| matches!(p.1, Ty::Adt(OPTION, _))) { some = args.iter().cloned().chain((args.len()..ps.len()).map(|_| Arg { name: None, mt: false, e: Expr { k: EK::Name("None".into()), sp } })).collect(); &some[..] } else { args };
        if args.len() != ps.len() { return errh("arguments", sp, format!("`{}` takes {} value(s), here are {}", s.name, ps.len(), args.len()), sg()) }
        let mut slot: Vec<Option<&Arg>> = vec![None; ps.len()];
        for (i, a) in args.iter().enumerate() { let k = match &a.name { Some(n) => match ps.iter().position(|p| &p.0 == n) { Some(k) => k, None => return errh("arguments", a.e.sp, format!("no parameter is called `{n}`"), sg()) }, None => i }; if slot[k].is_some() { return errh("arguments", a.e.sp, format!("`{}` gets two values", ps[k].0), sg()) } slot[k] = Some(a) }
        let mut out = vec![]; let mut later = vec![];
        for (i, a) in slot.iter().enumerate() {
            let (a, p) = (a.unwrap(), &ps[i]); let t = p.1.subst(ta);
            if p.2 { if !a.mt { return errh("mut", a.e.sp, format!("`{}` changes this value", s.name), "say so: write `mut` before it") } let pl = self.place(&a.e, "be passed as `mut`")?; if !self.unify(&pl.ty, &t) { let (g, w) = (self.show(&pl.ty), self.show(&t)); return err("type", a.e.sp, format!("expected `{w}`, found `{g}`")) } out.push(Some(TArg::Mut(pl))) }
            else { if a.mt { return err("mut", a.e.sp, format!("`{}` does not change this value, remove `mut`", s.name)) }
                // functions without written types are checked last, when the other values have fixed the types
                if matches!(a.e.k, EK::Lambda(..)) { later.push((i, a, t)); out.push(None); continue }
                let x = self.expr(&a.e, Some(&t))?;
                // a value where a browser takes one that may be missing: as in JavaScript, it is simply given
                let x = if s.name.starts_with("Web.") && matches!(t, Ty::Adt(OPTION, _)) && !matches!(self.zonk(&x.ty), Ty::Adt(OPTION, _) | Ty::Var(_) | Ty::Err) { let w = Expr { k: EK::Call(Box::new(Expr { k: EK::Name("Some".into()), sp: a.e.sp }), vec![a.clone()]), sp: a.e.sp }; self.expr(&w, Some(&t))? } else { x };
                out.push(Some(TArg::Val(self.fit(x, &t, a.e.sp)?))) }
        }
        for (i, a, t) in later { let x = self.expr(&a.e, Some(&t))?; out[i] = Some(TArg::Val(self.fit(x, &t, a.e.sp)?)) }
        Ok(out.into_iter().flatten().collect())
    }
    fn call(&mut self, id: u32, recv: Option<(&Expr, TE)>, args: &[Arg], want: Option<&Ty>, sp: Span) -> R {
        self.wake(id); let s = self.p.fns[id as usize].sig.clone();
        if self.rules.hidden.contains(&s.name) && self.home(sp) != home_of(&s.name) { return errh("private", sp, format!("`{}` belongs to the inside of its package", s.name), "its author did not write `pub` before it") }
        if s.name.ends_with('_') && !self.inner && !self.user.contains(&s.sp.f) { return errh("private", sp, format!("`{}` is private to the library", s.name), "names that end with `_` are not for use from outside") } let ta = self.fresh(&s, sp); self.uses(&s.needs, sp);
        let mut a = vec![];
        if let Some((r, x)) = &recv {
            let t = s.ps[0].1.subst(&ta); self.unify(&x.ty, &t);
            if s.ps[0].2 { a.push(TArg::Mut(self.place(r, "change")?)) } else { a.push(TArg::Val(x.clone())) }
        }
        let ret = s.ret.subst(&ta);
        // the expected type helps only when the result alone decides it (`let u: User = Json.decode(s)?` is handled by fit)
        if let Some(w) = want { if s.tps.len() == 1 && s.ps.iter().all(|p| p.1 != Ty::Param(0)) && matches!(s.ret, Ty::Param(_)) { self.unify(&ret, w); } }
        // `let l: List<u8> = List.filled(9, 0)`: here the value must have exactly the expected type
        if let Some(w @ (Ty::List(_) | Ty::Map(..))) = want { let mut open = false; w.map(&mut |t| { open |= matches!(t, Ty::Var(_) | Ty::Err); None }); if !open && matches!((&s.ret, w), (Ty::List(_), Ty::List(_)) | (Ty::Map(..), Ty::Map(..))) { self.unify(&ret, w); } }
        a.extend(self.args(&s, &ta, recv.is_some() as usize, args, sp)?);
        let roots: Vec<usize> = a.iter().filter_map(|x| if let TArg::Mut(p) = x { Some(p.local) } else { None }).collect();
        if roots.iter().enumerate().any(|(i, r)| roots[..i].contains(r)) { return err("mut", sp, "one value is passed as `mut` twice") }
        // `(0).until(n).map(f)` needs no list of numbers in between
        if s.name == "List.map" && matches!(a.first(), Some(TArg::Val(TE { k: TK::Call(u, ..), .. })) if self.p.fns[*u as usize].sig.name == "i64.until") && let Some(both) = self.p.fns.iter().position(|f| f.sig.name == "i64.until_map_") {
            self.wake(both as u32); if let TArg::Val(TE { k: TK::Call(_, _, mut xs), .. }) = a.remove(0) { xs.extend(a); return Ok(te(TK::Call(both as u32, vec![ta[1].clone()], xs), ret, sp)) } unreachable!()
        }
        Ok(te(TK::Call(id, ta, a), ret, sp))
    }
    fn variant(&mut self, en: Option<&str>, n: &str, args: &[Arg], want: Option<&Ty>, sp: Span) -> R {
        let (id, vi) = self.find_var(en, n, want, sp)?; let d = self.p.adts[id as usize].clone();
        let ta: Vec<Ty> = d.tps.iter().map(|_| self.var()).collect(); let t = Ty::Adt(id, ta.clone());
        if let Some(w) = want { if matches!(w, Ty::Adt(i, _) if *i == id) { self.unify(&t, w); } }
        let fs = &d.vars[vi].1; if fs.len() != args.len() { return errh("arguments", sp, format!("`{n}` holds {} value(s), here are {}", fs.len(), args.len()), format!("`{}.{n}{}`", d.name, if fs.is_empty() { String::new() } else { format!("({})", fs.iter().map(|f| self.show(&f.1)).collect::<Vec<_>>().join(", ")) })) }
        let mut v = vec![]; for (a, (_, ft)) in args.iter().zip(fs) { let ft = ft.subst(&ta); let x = self.expr(&a.e, Some(&ft))?; v.push(self.fit(x, &ft, a.e.sp)?) }
        Ok(te(TK::New(id, vi, v), t, sp))
    }
    fn find_var(&mut self, en: Option<&str>, n: &str, want: Option<&Ty>, sp: Span) -> Res<(u32, usize)> {
        let c = self.var_ix.get(n).cloned().unwrap_or_default();
        if let Some(e) = en {
            let id = match self.adt_ix.get(e) { Some(i) => *i, None => return err("unknown_type", sp, format!("no enum is called `{e}`")) };
            if let Some(x) = c.iter().find(|x| x.0 == id) { return Ok(*x) }
            let d = &self.p.adts[id as usize]; if d.is_struct { return errh("unknown_name", sp, format!("`{e}` has no function `{n}`"), format!("add it: `fn {e}.{n}() {{ }}`")) }
            return errh("unknown_variant", sp, format!("`{e}` has no variant `{n}`"), near(n, d.vars.iter().map(|v| &v.0)).map_or_else(|| d.vars.iter().map(|v| v.0.as_str()).collect::<Vec<_>>().join(", "), |x| format!("did you mean `{x}`?")));
        }
        if let Some(Ty::Adt(i, _)) = want { if let Some(x) = c.iter().find(|x| x.0 == *i) { return Ok(*x) } }
        // without a type to go by, the variants of the same package and of the library count
        let here = self.home(sp).to_string(); let c: Vec<_> = if self.rules.home.is_empty() { c } else { c.into_iter().filter(|x| { let d = &self.p.adts[x.0 as usize]; let h = home_of(&d.name); if h.is_empty() { here.is_empty() || self.std_adts > x.0 } else { h == here } }).collect() };
        match c.as_slice() { [x] => Ok(*x), [] => self.unknown(n, sp), _ => errh("ambiguous", sp, format!("several enums have `{n}`"), c.iter().map(|x| format!("`{}.{n}`", self.p.adts[x.0 as usize].name)).collect::<Vec<_>>().join(" or ")) }
    }

    // ---- match
    fn do_match(&mut self, s: &Expr, arms: &[Arm], want: Option<&Ty>, sp: Span) -> R {
        let x = self.expr(s, None)?; let st = self.zonk(&x.ty);
        let (mut out, mut ty): (Vec<TArm>, Option<Ty>) = (vec![], None); let mut rows: Vec<Vec<TPat>> = vec![];
        for a in arms {
            self.fx().scopes.push(vec![]);
            let r = (|| {
                let mut ps = vec![]; for p in &a.pats { if a.pats.len() > 1 && Self::binds(p) { return errh("pattern", p.sp, "a case with `|` cannot give names", "write two cases") } ps.push(self.pat(p, &st)?) }
                for (p, q) in ps.iter().zip(&a.pats) { if Self::missing(&self.p, &rows, std::slice::from_ref(p), std::slice::from_ref(&st)).is_none() && !rows.is_empty() { return err("unreachable", q.sp, "an earlier case already covers this") } if a.guard.is_none() { rows.push(vec![p.clone()]) } }
                let g = match &a.guard { Some(g) => { let t = self.expr(g, Some(&Ty::Bool))?; Some(self.fit(t, &Ty::Bool, g.sp)?) } None => None };
                let w = want.cloned().or(ty.clone()); let mut b = self.expr(&a.body, w.as_ref())?;
                if want == Some(&Ty::Unit) { b = self.to_unit(b)? }
                if b.ty != Ty::Never { match &ty { Some(t) => b = self.fit(b, &t.clone(), Self::tail(&a.body))?, None => ty = Some(b.ty.clone()) } }
                Ok(TArm { pats: ps, guard: g, body: b })
            })();
            self.fx().scopes.pop(); out.push(r?);
        }
        if st != Ty::Err { if let Some(m) = Self::missing(&self.p, &rows, &[TPat::Any], &[st]) { return errh("missing_case", sp, format!("no case for `{}`", m[0]), "add it, or cover the rest with `_ => ...`") } }
        Ok(te(TK::Match(Box::new(x), out), ty.unwrap_or(Ty::Never), sp))
    }
    fn binds(p: &Pat) -> bool { match &p.k { PK::Bind(_) => true, PK::Var(_, _, a) => a.iter().any(Self::binds), _ => false } }
    fn pat(&mut self, p: &Pat, t: &Ty) -> Res<TPat> {
        let t = self.zonk(t); let bad = |c: &Self, what: &str| { let s = c.show(&t); err("type", p.sp, format!("{what} never matches a value of type `{s}`")) };
        Ok(match &p.k {
            PK::Any => TPat::Any,
            PK::Bind(n) => TPat::Bind(self.bind(n, t, false)),
            PK::Int(v) => match t { Ty::Int(k) => { let x = self.num(*v, k, p.sp)?; if let TK::Int(b) = x.k { TPat::Int(b) } else { unreachable!() } } _ => return bad(self, "a number") },
            PK::Range(a, b) => match t { Ty::Int(k) => { let (lo, hi) = k.range(); for v in [a, b].into_iter().flatten() { self.num(*v, k, p.sp)?; } TPat::Range(a.unwrap_or(lo), b.unwrap_or(hi)) } _ => return bad(self, "a number") },
            PK::Bool(v) => if t == Ty::Bool { TPat::Bool(*v) } else { return bad(self, "a bool") },
            PK::Str(v) => if t == Ty::Str { TPat::Str(v.clone()) } else { return bad(self, "a text") },
            PK::Var(en, n, a) => {
                let Ty::Adt(ti, ta) = &t else { if t == Ty::Err { return Ok(TPat::Any) } return bad(self, "a variant") };
                let (id, vi) = self.find_var(en.as_deref(), n, Some(&t), p.sp)?; if id != *ti { let s = self.show(&t); return err("type", p.sp, format!("`{n}` is not a variant of `{s}`")) }
                let fs = self.p.adts[id as usize].vars[vi].1.clone(); if fs.len() != a.len() { return err("arguments", p.sp, format!("`{n}` holds {} value(s), the pattern has {}", fs.len(), a.len())) }
                TPat::Var(id, vi, a.iter().zip(&fs).map(|(q, f)| self.pat(q, &f.1.subst(ta))).collect::<Res<_>>()?)
            }
        })
    }
    /// An example value that `q` matches and no row does (Maranget's usefulness test), or None.
    fn missing(p: &Prog, rows: &[Vec<TPat>], q: &[TPat], tys: &[Ty]) -> Option<Vec<String>> {
        if q.is_empty() { return if rows.is_empty() { Some(vec![]) } else { None } }
        if let Ty::Int(k) = tys[0] {
            // numbers: cut the line at every border of a case and look at each piece
            let span = |x: &TPat| match x { TPat::Int(i) => Some((k.wide(*i), k.wide(*i))), TPat::Range(a, b) => Some((*a, *b)), _ => None }; let (lo, hi) = span(&q[0]).unwrap_or(k.range());
            let mut cuts = vec![lo]; for r in rows { if let Some((a, b)) = span(&r[0]) { for c in [a, b + 1] { if lo < c && c <= hi { cuts.push(c) } } } } cuts.sort(); cuts.dedup();
            if cuts.len() > 1 || rows.iter().any(|r| span(&r[0]).is_some()) || span(&q[0]).is_some() {
                for (i, a) in cuts.iter().enumerate() {
                    let b = cuts.get(i + 1).map_or(hi, |c| c - 1); let sr: Vec<_> = rows.iter().filter(|r| span(&r[0]).is_none_or(|(x, y)| x <= *a && b <= y)).map(|r| r[1..].to_vec()).collect();
                    if let Some(m) = Self::missing(p, &sr, &q[1..], &tys[1..]) { let near = 0.clamp(*a, b); let mut o = vec![near.to_string()]; o.extend(m); return Some(o) }
                }
                return None
            }
        }
        #[derive(Clone, PartialEq)] enum H { V(usize), B(bool), I(i64), S(String) }
        let head = |x: &TPat| match x { TPat::Var(_, i, _) => Some(H::V(*i)), TPat::Bool(b) => Some(H::B(*b)), TPat::Int(i) => Some(H::I(*i)), TPat::Str(s) => Some(H::S(s.clone())), _ => None };
        let kids = |h: &H| -> Vec<Ty> { if let (H::V(i), Ty::Adt(a, ta)) = (h, &tys[0]) { p.adts[*a as usize].vars[*i].1.iter().map(|f| f.1.subst(ta)).collect() } else { vec![] } };
        let spec = |r: &[TPat], h: &H, n: usize| -> Option<Vec<TPat>> { match head(&r[0]) { Some(x) if &x != h => None, _ => { let mut v = if let TPat::Var(_, _, a) = &r[0] { a.clone() } else { vec![TPat::Any; n] }; v.extend_from_slice(&r[1..]); Some(v) } } };
        let name = |h: &H| match h { H::V(i) => if let Ty::Adt(a, _) = &tys[0] { p.adts[*a as usize].vars[*i].0.clone() } else { "_".into() }, H::B(b) => b.to_string(), H::I(i) => i.to_string(), H::S(s) => format!("{s:?}") };
        let go = |h: &H| { let k = kids(h); let sr: Vec<_> = rows.iter().filter_map(|r| spec(r, h, k.len())).collect(); let n = k.len(); let mut t = k; t.extend_from_slice(&tys[1..]); let m = Self::missing(p, &sr, &spec(q, h, n)?, &t)?; let mut o = vec![if n == 0 { name(h) } else { format!("{}({})", name(h), m[..n].join(", ")) }]; o.extend_from_slice(&m[n..]); Some(o) };
        if let Some(h) = head(&q[0]) { return go(&h) }
        let seen: Vec<H> = rows.iter().filter_map(|r| head(&r[0])).collect();
        let all: Option<Vec<H>> = match &tys[0] { Ty::Bool => Some(vec![H::B(true), H::B(false)]), Ty::Adt(a, _) => Some((0..p.adts[*a as usize].vars.len()).map(H::V).collect()), _ => None };
        if let Some(all) = &all { if all.iter().all(|h| seen.contains(h)) { return all.iter().find_map(go) } }
        let rest: Vec<_> = rows.iter().filter(|r| head(&r[0]).is_none()).map(|r| r[1..].to_vec()).collect();
        let m = Self::missing(p, &rest, &q[1..], &tys[1..])?;
        let mut o = vec![match &all { Some(a) if !seen.is_empty() => { let h = a.iter().find(|h| !seen.contains(h)).unwrap(); let n = kids(h).len(); if n == 0 { name(h) } else { format!("{}({})", name(h), vec!["_"; n].join(", ")) } } _ => "_".into() }]; o.extend(m); Some(o)
    }
}

/// Replaces every type variable by the type that was found for it.
struct Zonk<'a> { c: &'a Ck, bad: Option<Span> }
impl Zonk<'_> {
    fn t(&mut self, t: &mut Ty, sp: Span) { *t = self.c.zonk(t); let mut b = false; t.map(&mut |x| { b |= matches!(x, Ty::Var(_)); None }); if b && self.bad.is_none() { self.bad = Some(sp) } }
    fn place(&mut self, p: &mut Place, sp: Span) { self.t(&mut p.ty, sp); for s in &mut p.steps { match s { Step::Idx(e, t) => { self.te(e); self.t(t, sp) } Step::Key(e) => self.te(e), _ => {} } } }
    fn te(&mut self, e: &mut TE) {
        let sp = e.sp; self.t(&mut e.ty, sp);
        match &mut e.k {
            TK::Unit | TK::Int(_) | TK::Float(_) | TK::Bool(_) | TK::Str(_) | TK::Local(_) | TK::Break | TK::Continue => {}
            TK::Concat(v) | TK::List(v) | TK::New(_, _, v) | TK::Op(_, v) => for x in v { self.te(x) },
            TK::Map(v) => for (a, b) in v { self.te(a); self.te(b) },
            TK::FnRef(_, t) => for x in t { self.t(x, sp) },
            TK::Call(_, t, a) => { for x in t { self.t(x, sp) } for x in a { match x { TArg::Val(v) => self.te(v), TArg::Mut(p) => self.place(p, sp) } } }
            TK::CallV(f, a) => { self.te(f); for x in a { self.te(x) } }
            TK::Field(a, _) | TK::Neg(a) | TK::Not(a) | TK::Conv(a) | TK::Discard(a) => self.te(a),
            TK::Index(a, b) | TK::Bin(_, a, b) => { self.te(a); self.te(b) }
            TK::If(a, b, c) => { self.te(a); self.te(b); if let Some(c) = c { self.te(c) } }
            TK::Match(s, v) => { self.te(s); for a in v { if let Some(g) = &mut a.guard { self.te(g) } self.te(&mut a.body) } }
            TK::Block(v, l) => {
                for s in v { match s {
                    TS::Let(_, x) | TS::Expr(x) | TS::Assert(x, _) => self.te(x), TS::Set(p, _, x, _) => { self.place(p, sp); self.te(x) } TS::While(a, b) => { self.te(a); self.te(b) }
                    TS::Range { lo, hi, body, .. } => { self.te(lo); self.te(hi); self.te(body) } TS::Each { list, body, .. } => { self.te(list); self.te(body) }
                } }
                if let Some(l) = l { self.te(l) }
            }
            TK::Lambda(l) => { for t in &mut l.locals { *t = self.c.zonk(t) } self.te(&mut l.body) }
            TK::Return(v) => if let Some(v) = v { self.te(v) },
            TK::Provide(v, b) => { for (_, x) in v { if let Some(x) = x { self.te(x) } } self.te(b) }
        }
    }
}
/// A value on its way to the browser; a function written in place becomes one that the browser can call.
fn js_of(e: &Expr) -> Expr {
    let sp = e.sp; let f = match &e.k { EK::Lambda(ps, _) => format!("back{}", ps.len()), _ => "of".into() };
    Expr { k: EK::Method(Box::new(Expr { k: EK::Name("Js".into()), sp }), f, vec![Arg { name: None, mt: false, e: e.clone() }]), sp }
}
