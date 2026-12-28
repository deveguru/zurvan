//! Packages: code of other people, with a name of its own and only the powers the project allows.
//! A package is one text file with its sources. Its names are seen from outside as `Shop.price`, and only those with `pub`.
//! Inside, it sees itself, the library and the packages it names, never the project. What it touches is known from the
//! `needs` of its functions, which the compiler checks, so a list of allowed services is a real limit.
use crate::{ast::*, diag::*};
use std::collections::{BTreeMap, HashMap, HashSet};

/// A package as the project uses it. `sees`: the names of the packages it may use itself.
#[derive(Clone, Debug, Default)] pub struct Pack { pub name: String, pub alias: String, pub files: Vec<(String, String)>, pub allow: Vec<String>, pub sees: Vec<String>, /** only another package uses it */ pub through: bool }
/// `ali/red-shop` is called `RedShop`.
pub fn alias(name: &str) -> Option<String> {
    let (o, n) = name.split_once('/')?; let ok = |s: &str| !s.is_empty() && s.len() < 40 && s.starts_with(|c: char| c.is_ascii_lowercase()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') && !s.ends_with('-') && !s.contains("--");
    if !ok(o) || !ok(n) { return None } Some(n.split('-').map(|p| p[..1].to_uppercase() + &p[1..]).collect())
}
/// What stands in front of a declaration.
#[derive(Clone, Copy, Default, Debug)] pub struct Mark { pub open: bool, pub closed: bool }
/// What the checker has to know about packages.
#[derive(Default)] pub struct Rules { /** which package a file belongs to */ pub home: HashMap<u32, String>, /** types that only their package makes and opens */ pub closed: HashSet<String>, /** methods without `pub` */ pub hidden: HashSet<String>, /** services that a package may use only in part, with their number in the program */ pub limits: HashMap<String, Vec<(String, u32)>> }
/// `Http:api.example.com` allows one host; `Http` all of them.
pub fn may(allow: &[String], service: &str) -> bool { allow.iter().any(|a| a.split(':').next() == Some(service)) }
/// The hosts or folders of a service, when it is not allowed as a whole.
pub fn narrow(allow: &[String], service: &str) -> Option<Vec<String>> { if allow.iter().any(|a| a == service) { return None } let l: Vec<String> = allow.iter().filter_map(|a| a.strip_prefix(service)?.strip_prefix(':').map(String::from)).collect(); if l.is_empty() { None } else { Some(l) } }
pub fn home_of(name: &str) -> &str { name.split_once('.').map_or("", |x| x.0) }

/// The names a package or the project declares, true: with `pub`.
#[derive(Default)] pub struct Names { all: HashMap<String, bool>, types: HashSet<String> }
pub fn declared(items: &[Item], marks: &[Mark]) -> Names {
    let mut n = Names::default(); for (i, m) in items.iter().zip(marks) { match i {
        Item::Fn(f) if f.recv.is_none() => { n.all.insert(f.name.clone(), m.open); }
        Item::Struct { name, .. } | Item::Enum { name, .. } | Item::Service { name, .. } | Item::Agent { name, .. } => { n.all.insert(name.clone(), m.open); n.types.insert(name.clone()); }
        Item::Const { name, .. } => { n.all.insert(name.clone(), m.open); } _ => {} } }
    if items.iter().any(|i| matches!(i, Item::Route { .. })) { n.all.insert("app".into(), true); } n
}
/// The services of the computer that a package touches, each with the first function that says so.
pub fn touches(items: &[Item], builtin: &HashSet<String>, own: &Names) -> BTreeMap<String, (String, Span)> {
    let mut o = BTreeMap::new(); let mut add = |n: &str, f: String, sp: Span| { if builtin.contains(n) && !own.all.contains_key(n) { o.entry(n.to_string()).or_insert((f, sp)); } };
    for i in items { match i { Item::Fn(f) | Item::Route { f, .. } => { let name = match &f.recv { Some(r) => format!("{r}.{}", f.name), None => f.name.clone() }; if name != "main" { for (n, sp) in &f.needs { add(n, name.clone(), *sp) } } } Item::Agent { name, sp, .. } => add("Ai", name.clone(), *sp), _ => {} } } o
}

/// Gives every name its full form: `price` inside of the package `Shop` becomes `Shop.price`.
pub struct Scope<'a> { pub me: Option<&'a str>, pub own: &'a Names, /** names of the project, which a package must not reach */ pub root: Option<&'a Names>, pub packs: &'a HashMap<String, Names>, pub sees: &'a [String], pub locals: Vec<Vec<String>>, pub tps: Vec<String>, pub errs: Vec<Diag> }
impl Scope<'_> {
    fn local(&self, n: &str) -> bool { self.locals.iter().flatten().any(|x| x == n) }
    fn bad(&mut self, code: &'static str, sp: Span, m: String, h: &str) { self.errs.push(Diag { code, msg: m, sp, help: if h.is_empty() { None } else { Some(h.into()) } }) }
    fn pack(&self, n: &str) -> bool { !self.local(n) && !self.own.all.contains_key(n) && self.sees.iter().any(|s| s == n) }
    /// `Shop.price`, seen from outside.
    fn from(&mut self, p: &str, n: &str, sp: Span) -> String {
        match self.packs.get(p).and_then(|x| x.all.get(n)) { Some(true) => {} Some(false) => self.bad("private", sp, format!("`{n}` belongs to the inside of the package `{p}`"), "its author did not write `pub` before it"),
            None => { let mut l: Vec<_> = self.packs.get(p).map_or(vec![], |x| x.all.iter().filter(|x| *x.1).map(|x| x.0.clone()).collect()); l.sort(); self.bad("unknown_name", sp, format!("the package `{p}` has no `{n}`"), &format!("it has: {}", l.join(", "))) } }
        format!("{p}.{n}")
    }
    /// A name of a type or a service, also `Shop.Order`.
    fn ty_name(&mut self, n: &mut String, sp: Span) {
        if let Some((p, x)) = n.clone().split_once('.') { if self.pack(p) { *n = self.from(p, x, sp) } else { self.bad("unknown_name", sp, format!("no package is called `{p}`"), "`zurvan packages` shows the ones of this project") } return }
        if self.tps.contains(n) { return } self.free(n, sp)
    }
    fn free(&mut self, n: &mut String, sp: Span) {
        if self.own.all.contains_key(n.as_str()) { if let Some(m) = self.me { *n = format!("{m}.{n}") } } else if self.root.is_some_and(|r| r.all.contains_key(n.as_str())) { self.bad("unknown_name", sp, format!("nothing is called `{n}` in this package"), "a package does not see the project that uses it") }
    }
    fn ty(&mut self, t: &mut TyE) { match &mut t.k { TyK::Name(n, a) => { self.ty_name(n, t.sp); for x in a { self.ty(x) } } TyK::Opt(a) => self.ty(a), TyK::Fn(a, r) => { for x in a { self.ty(x) } self.ty(r) } TyK::Unit => {} } }
    fn bind(&mut self, n: &str) { self.locals.last_mut().unwrap().push(n.into()) }
    fn inside(&mut self, f: impl FnOnce(&mut Self)) { self.locals.push(vec![]); f(self); self.locals.pop(); }
    fn pat(&mut self, p: &mut Pat) { match &mut p.k { PK::Bind(n) => { let n = n.clone(); self.bind(&n) } PK::Var(e, _, a) => { if let Some(e) = e { self.ty_name(e, p.sp) } for x in a { self.pat(x) } } _ => {} } }
    fn block(&mut self, b: &mut Block) { self.inside(|s| { for x in &mut b.st { s.stmt(x) } if let Some(l) = &mut b.last { s.expr(l) } }) }
    fn stmt(&mut self, t: &mut Stmt) {
        match &mut t.k {
            SK::Let { name, ty, val, .. } => { if let Some(t) = ty { self.ty(t) } self.expr(val); let n = name.clone(); self.bind(&n) }
            SK::Set { place, val, .. } => { self.expr(place); self.expr(val) } SK::Expr(e) | SK::Assert(e) => self.expr(e), SK::While(c, b) => { self.expr(c); self.block(b) }
            SK::WhileLet(p, e, b) => { self.expr(e); self.inside(|s| { s.pat(p); s.block(b) }) }
            SK::For(n, a, to, b) => { self.expr(a); if let Some((t, _)) = to { self.expr(t) } let n = n.clone(); self.inside(|s| { s.bind(&n); s.block(b) }) }
        }
    }
    pub fn expr(&mut self, e: &mut Expr) {
        let sp = e.sp;
        match &mut e.k {
            EK::Unit | EK::Int(_) | EK::Float(_) | EK::Bool(_) | EK::Dot(_) | EK::Break | EK::Continue => {}
            EK::Str(v) => for p in v { if let SPart::Ex(e) = p { self.expr(e) } },
            EK::Name(n) if self.me.is_some() && n == "serve" && !self.local(n) => self.bad("package", sp, "a package cannot open a server".into(), "give the project a `pub fn` that answers a `Request`"),
            EK::Name(n) if !self.local(n) && !self.own.all.contains_key(n.as_str()) && self.packs.contains_key(n.as_str()) && !self.pack(n) => { let m = format!("`{n}` is used by another package, not here"); self.bad("unknown_name", sp, m, "add it with `zurvan add` to use it yourself") }
            EK::Name(n) => if !self.local(n) { if self.pack(n) { let m = format!("`{n}` is a package"); self.bad("type", sp, m, "take something out of it: `Shop.price(...)`") } else { self.free(n, sp) } },
            EK::List(v) => for x in v { self.expr(x) }, EK::Map(v) => for (a, b) in v { self.expr(a); self.expr(b) },
            EK::Struct(n, v, b) => { self.ty_name(n, sp); for x in v { self.expr(&mut x.1) } if let Some(b) = b { self.expr(b) } }
            EK::Call(f, a) => { self.expr(f); for x in a { self.expr(&mut x.e) } }
            EK::Method(r, n, a) => {
                for x in a.iter_mut() { self.expr(&mut x.e) }
                if let EK::Name(p) = &r.k { if self.pack(p) { let full = self.from(&p.clone(), n, sp); let f = Expr { k: EK::Name(full), sp: r.sp }; let a = std::mem::take(a); e.k = EK::Call(Box::new(f), a); return } } self.expr(r)
            }
            EK::Field(b, n) => { if let EK::Name(p) = &b.k { if self.pack(p) { let full = self.from(&p.clone(), n, sp); e.k = EK::Name(full); return } } self.expr(b) }
            EK::Index(a, b) | EK::Bin(_, a, b) | EK::Or(a, b) => { self.expr(a); self.expr(b) } EK::Neg(a) | EK::Not(a) | EK::Try(a) | EK::Fail(a) => self.expr(a),
            EK::If(c, t, f) => { self.expr(c); self.expr(t); if let Some(f) = f { self.expr(f) } }
            EK::Match(x, arms) => { self.expr(x); for a in arms { self.inside(|s| { for p in &mut a.pats { s.pat(p) } if let Some(g) = &mut a.guard { s.expr(g) } s.expr(&mut a.body) }) } }
            EK::Block(b) => self.block(b), EK::Lambda(ps, b) => self.inside(|s| { for (n, t) in ps { if let Some(t) = t { s.ty(t) } s.bind(n) } s.expr(b) }),
            EK::Catch(a, n, b) => { self.expr(a); self.inside(|s| { s.bind(n); s.expr(b) }) } EK::Return(a) => if let Some(a) = a { self.expr(a) },
            EK::Provide(n, v, b) => { self.ty_name(n, sp); for x in v { self.expr(&mut x.1) } self.block(b) }
        }
    }
    fn func(&mut self, f: &mut FnD) {
        self.tps = f.tps.iter().map(|x| x.0.clone()).collect(); for (_, b) in &mut f.tps { if let Some(b) = b { if self.own.all.contains_key(b.as_str()) { self.ty_name(b, f.sp) } } }
        if let (Some(m), Some(r)) = (self.me, &mut f.recv) { if self.own.types.contains(r.as_str()) { *r = format!("{m}.{r}") } else { let t = format!("a package adds methods only to its own types, `{r}` is not one"); self.bad("package", f.sp, t, "write a plain function that takes the value") } }
        for p in &mut f.ps { if p.name != "self" { self.ty(&mut p.ty) } } if let Some(t) = &mut f.ret { self.ty(t) } if let Some(Some(t)) = &mut f.fails { self.ty(t) }
        for (n, sp) in &mut f.needs { self.ty_name(n, *sp) }
        if let Some(b) = &mut f.body { self.inside(|s| { for p in &f.ps { s.bind(&p.name) } s.block(b) }) } self.tps.clear();
    }
    pub fn item(&mut self, i: &mut Item) {
        let me = self.me; let full = |n: &mut String| if let Some(m) = me { *n = format!("{m}.{n}") };
        match i {
            Item::Fn(f) => { self.func(f); if let (Some(_), None) = (me, &f.recv) { if f.body.is_none() { self.bad("package", f.sp, "a package cannot declare `extern` functions".into(), "") } full(&mut f.name) } }
            Item::Struct { name, tps, fields, .. } => { self.tps = tps.clone(); for f in fields { self.ty(&mut f.1) } self.tps.clear(); full(name) }
            Item::Enum { name, tps, vars, .. } => { self.tps = tps.clone(); for v in vars { for t in &mut v.1 { self.ty(t) } } self.tps.clear(); full(name) }
            Item::Const { name, ty, val, .. } => { if let Some(t) = ty { self.ty(t) } self.expr(val); full(name) }
            Item::Test(_, f) => self.func(f), Item::Service { name, ops, .. } => { for f in ops { self.func(f) } full(name) }
            Item::Route { .. } | Item::Agent { .. } => {}
        }
    }
}
