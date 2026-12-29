//! The front of the compiler: from texts to a checked program, and on to a web page. It needs no computer around it, so it
//! also runs inside a page (`crates/play`).
use crate::{ast::{FnD, Item}, check, diag::*, expand, ir::*, lex, lower, opt, pack::{self, Mark, Pack, Rules, Scope}, parse, wasm};
use std::collections::{HashMap, HashSet};

macro_rules! libs { ($($n:literal)*) => { &[("std", include_str!("prelude.zur")), $(($n, include_str!(concat!("lib/", $n, ".zur")))),*] } }
/// The standard library, written in Zurvan. The first file is always there, the others when a program uses one of their names.
pub const LIBS: &[(&str, &str)] = libs!["text" "math" "time" "data" "persian" "web" "sys" "ai" "corpus" "science" "ml" "formats" "encode" "measure" "sketch" "words" "calendar" "site" "game" "engines" "js" "browser" "net" "draw" "office" "tools" "paper" "chain" "tensor"];
/// Names that a library file declares: types first, then everything callable.
fn exports(src: &str) -> (HashSet<&str>, HashSet<&str>) {
    let (mut t, mut f) = (HashSet::new(), HashSet::new()); let id = |s: &str| s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(s.len());
    for l in src.lines() { for k in ["struct ", "enum ", "service "] { if let Some(r) = l.strip_prefix(k) { t.insert(&r[..id(r)]); } } for k in ["fn ", "extern fn ", "const "] { if let Some(r) = l.strip_prefix(k) { f.insert(&r[..id(r)]); } } } (t, f)
}
fn names(src: &str, out: &mut HashSet<String>) { fn go(t: &[lex::Tok], o: &mut HashSet<String>) { for t in t { match &t.t { lex::T::Id(s) => { o.insert(s.clone()); } lex::T::Str(p) => for p in p { if let lex::Part::Ex(t) = p { go(t, o) } }, _ => {} } } } if let Ok(t) = lex::lex(src, 0) { go(&t, out) } }
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] use crate::webapi::{help as web_help, pack as web_part};
#[cfg(not(all(feature = "full", not(target_arch = "wasm32"))))] fn web_part(_: &HashSet<String>) -> Option<Pack> { None }
#[cfg(not(all(feature = "full", not(target_arch = "wasm32"))))] fn web_help(_: &str) -> Option<String> { None }
pub fn compile(src: Vec<(String, String)>) -> Result<IProg, (Files, Vec<Diag>)> { compile_with(src, &[]) }
/// The same with packages: each one is checked against what the project allows, and gets a name space of its own.
pub fn compile_with(src: Vec<(String, String)>, packs: &[Pack]) -> Result<IProg, (Files, Vec<Diag>)> {
    let mut files = Files::new(LIBS.iter().map(|l| (format!("<{}>", l.0), l.1.to_string())).collect()); let n = LIBS.len(); files.0.extend(src); let root = files.0.len(); let mut spans = vec![];
    // the part of the web that the program names, as a package of its own
    let mut words = HashSet::new(); let mut mine = HashSet::new(); for f in files.0.iter().skip(n) { names(&f.1, &mut words); mine.extend(exports(&f.1).0.into_iter().map(String::from)) } let web = if mine.contains("Web") || packs.iter().any(|p| p.alias == "Web") { None } else { web_part(&words) }; let more: Vec<Pack>; let packs = if let Some(w) = web { more = packs.iter().cloned().chain([w]).collect(); &more[..] } else { packs };
    for p in packs { let a = files.0.len(); files.0.extend(p.files.iter().map(|f| (format!("<{}>/{}", p.name, f.0), f.1.clone()))); spans.push(a..files.0.len()) }
    let mut used = HashSet::new(); let mut own = HashSet::new(); for (i, f) in files.0.iter().enumerate().skip(n) { names(&f.1, &mut used); if i < root { own.extend(exports(&f.1).0.into_iter().map(String::from)) } }
    // a program may use a library name for its own type; then that library stays out
    let ex: Vec<_> = LIBS.iter().map(|l| exports(l.1)).collect(); let mut take = vec![false; n]; take[0] = true; let mut again = true;
    while again { again = false; for i in 1..n { if !take[i] && !ex[i].0.iter().any(|t| own.contains(*t)) && ex[i].0.iter().chain(&ex[i].1).any(|x| used.contains(*x)) { take[i] = true; again = true; names(LIBS[i].1, &mut used) } } }
    let (mut items, mut errs): (Vec<(Item, bool)>, Vec<Diag>) = (vec![], vec![]);
    for i in 0..root { if i < n && !take[i] { continue } match parse::parse(&files.0[i].1, i as u32) { // the program's own `Mail` takes the place of the library's functions with that name
        Ok(v) => items.extend(v.into_iter().filter(|x| i >= n || !matches!(x, Item::Fn(FnD { recv: Some(r), .. }) if own.contains(r))).map(|x| (x, i < n))), Err(d) => errs.push(d) } }
    let mut limits: Vec<(String, Vec<String>)> = vec![]; let mut rules = Rules::default(); let mut theirs: Vec<Vec<(Item, bool)>> = vec![]; let builtin: HashSet<String> = items.iter().filter_map(|i| if let (Item::Service { name, .. }, true) = i { Some(name.clone()) } else { None }).collect();
    for (p, r) in packs.iter().zip(&spans) {
        let (mut all, mut marks) = (vec![], vec![]); for i in r.clone() { rules.home.insert(i as u32, p.alias.clone()); match parse::marked(&files.0[i].1, i as u32) { Ok((v, m)) => { all.extend(v); marks.extend(m) } Err(d) => errs.push(d) } }
        for (x, m) in all.iter().zip(&marks) { match x { Item::Struct { name, .. } if m.closed => { rules.closed.insert(format!("{}.{name}", p.alias)); } Item::Fn(FnD { recv: Some(t), name, .. }) if !m.open => { rules.hidden.insert(format!("{}.{t}.{name}", p.alias)); } _ => {} } }
        for (s, (f, sp)) in pack::touches(&all, &builtin, &pack::declared(&all, &marks)) { if !pack::may(&p.allow, &s) { errs.push(Diag { code: "not_allowed", msg: format!("`{f}` of the package {} touches `{s}`, and this project does not allow that", p.name), sp, help: Some(format!("if it is right: `zurvan add {} --allow {}`", p.name, p.allow.iter().cloned().chain([s.clone()]).collect::<Vec<_>>().join(","))) }) } }
        for s in &builtin { if let Some(l) = pack::narrow(&p.allow, s) { rules.limits.entry(p.alias.clone()).or_default().push((s.clone(), limits.len() as u32)); limits.push((s.clone(), l)) } }
        theirs.push(all.into_iter().zip(marks).filter(|(i, _)| !matches!(i, Item::Test(..)) && !matches!(i, Item::Fn(f) if f.recv.is_none() && f.name == "main")).map(|(i, m)| (i, m.open)).collect());
    }
    let user = n as u32..files.0.len() as u32; let done = (|| -> Result<(), Diag> {
        items = expand::expand(std::mem::take(&mut items), &mut files)?; if packs.is_empty() { return Ok(()) }
        let split = |v: &[(Item, bool)]| -> (Vec<Item>, Vec<Mark>) { (v.iter().map(|x| x.0.clone()).collect(), v.iter().map(|x| Mark { open: x.1, closed: false }).collect()) };
        let mut known = HashMap::new(); for (p, v) in packs.iter().zip(&mut theirs) { let at = files.0.len(); let had = v.iter().any(|i| matches!(i.0, Item::Route { .. })); *v = expand::expand(std::mem::take(v), &mut files)?; if files.0.len() > at { rules.home.insert(at as u32, p.alias.clone()); } if had { for x in v.iter_mut() { if matches!(&x.0, Item::Fn(f) if f.name == "app") { x.1 = true } } } let (a, b) = split(v); known.insert(p.alias.clone(), pack::declared(&a, &b)); }
        let mine: Vec<Item> = items.iter().filter(|x| !x.1).map(|x| x.0.clone()).collect(); let mine = pack::declared(&mine, &vec![Mark::default(); mine.len()]); let sees: Vec<String> = packs.iter().filter(|p| !p.through).map(|p| p.alias.clone()).collect(); let scope = |me, own, root, sees| Scope { me, own, root, packs: &known, sees, locals: vec![], tps: vec![], errs: vec![] };
        let mut s = scope(None, &mine, None, &sees); for x in items.iter_mut().filter(|x| !x.1) { s.item(&mut x.0) } errs.append(&mut s.errs);
        for (p, v) in packs.iter().zip(&mut theirs) { let mut s = scope(Some(&p.alias), &known[&p.alias], Some(&mine), &p.sees); for x in v.iter_mut() { s.item(&mut x.0) } errs.append(&mut s.errs); } Ok(())
    })(); if let Err(d) = done { errs.push(d) }
    if errs.is_empty() { items.extend(theirs.into_iter().flatten().map(|x| (x.0, false))); let closed = rules.closed.iter().cloned().collect(); let part: HashMap<u32, Vec<(String, u32)>> = rules.home.iter().filter_map(|(f, a)| Some((*f, rules.limits.get(a)?.clone()))).collect(); let (p, e) = check::check(items, user, rules); if e.is_empty() { let mut p = lower::lower(&p, &files, part); p.closed = closed; p.limits = limits; return Ok(p) } errs = e }
    for d in &mut errs { if let Some(h) = web_help(&d.msg) { d.help = Some(h) } } errs.sort_by_key(|d| (d.sp.f, d.sp.s)); errs.dedup_by_key(|d| (d.sp.f, d.sp.s, d.code)); Err((files, errs))
}
/// What a package touches: service, the first function that says so, and where.
pub fn powers(files: &[(String, String)]) -> Result<Vec<(String, String, String)>, String> {
    let f = Files::new(files.to_vec()); let mut builtin = HashSet::new(); for l in LIBS { for x in l.1.lines() { if let Some(r) = x.strip_prefix("service ") { builtin.insert(r.split([' ', '{']).next().unwrap_or("").to_string()); } } }
    let (mut all, mut marks) = (vec![], vec![]); for i in 0..files.len() { let (v, m) = parse::marked(&files[i].1, i as u32).map_err(|d| f.show(&d))?; all.extend(v); marks.extend(m) }
    Ok(pack::touches(&all, &builtin, &pack::declared(&all, &marks)).into_iter().map(|(s, (n, sp))| (s, n, f.at(sp))).collect())
}
/// The program for a page: its code, its head (JSON), and the built-in functions it uses.
pub fn pack(mut p: IProg) -> Result<(Vec<u8>, String, Vec<String>), String> {
    let room = |p: &IProg| p.fns.iter().flat_map(|f| f.blocks.iter().flatten()).map(|i| match i { crate::ir::I::Rt(_, _, a, _) | crate::ir::I::New(_, _, _, a) => a.len(), _ => 0 }).max().unwrap_or(0).max(16);
    opt::optimize(&mut p); let keep = opt::used(&p); let (code, used) = wasm::compile(&p, &keep)?; let buf = room(&p); for f in &mut p.fns { f.blocks.clear(); f.name.clear() }
    let names = wasm::names(&used); let head = serde_json::json!({ "names": names, "room": buf, "prog": p }).to_string(); let names = names.iter().map(|n| n.to_string()).collect(); Ok((code, head, names))
}
