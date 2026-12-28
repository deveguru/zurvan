//! The front of the compiler: from texts to a checked program, and on to a web page. It needs no computer around it, so it
//! also runs inside a page (`crates/play`).
use crate::{ast::Item, check, diag::*, ir::*, lex, lower, opt, parse, wasm};
use std::collections::HashSet;

macro_rules! libs { ($($n:literal)*) => { &[("std", include_str!("prelude.zur")), $(($n, include_str!(concat!("lib/", $n, ".zur")))),*] } }
/// The standard library, written in Zurvan. The first file is always there, the others when a program uses one of their names.
pub const LIBS: &[(&str, &str)] = libs!["text" "math" "time" "data" "persian" "web" "sys" "ai" "science" "ml" "formats" "site" "game" "browser"];
/// Names that a library file declares: types first, then everything callable.
fn exports(src: &str) -> (HashSet<&str>, HashSet<&str>) {
    let (mut t, mut f) = (HashSet::new(), HashSet::new()); let id = |s: &str| s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(s.len());
    for l in src.lines() { for k in ["struct ", "enum ", "service "] { if let Some(r) = l.strip_prefix(k) { t.insert(&r[..id(r)]); } } for k in ["fn ", "extern fn ", "const "] { if let Some(r) = l.strip_prefix(k) { f.insert(&r[..id(r)]); } } } (t, f)
}
fn names(src: &str, out: &mut HashSet<String>) { fn go(t: &[lex::Tok], o: &mut HashSet<String>) { for t in t { match &t.t { lex::T::Id(s) => { o.insert(s.clone()); } lex::T::Str(p) => for p in p { if let lex::Part::Ex(t) = p { go(t, o) } }, _ => {} } } } if let Ok(t) = lex::lex(src, 0) { go(&t, out) } }
pub fn compile(src: Vec<(String, String)>) -> Result<IProg, (Files, Vec<Diag>)> {
    let mut files = Files::new(LIBS.iter().map(|l| (format!("<{}>", l.0), l.1.to_string())).collect()); let n = LIBS.len(); files.0.extend(src);
    let mut used = HashSet::new(); let mut own = HashSet::new(); for f in &files.0[n..] { names(&f.1, &mut used); own.extend(exports(&f.1).0.into_iter().map(String::from)) }
    // a program may use a library name for its own type; then that library stays out
    let ex: Vec<_> = LIBS.iter().map(|l| exports(l.1)).collect(); let mut take = vec![false; n]; take[0] = true; let mut again = true;
    while again { again = false; for i in 1..n { if !take[i] && !ex[i].0.iter().any(|t| own.contains(*t)) && ex[i].0.iter().chain(&ex[i].1).any(|x| used.contains(*x)) { take[i] = true; again = true; names(LIBS[i].1, &mut used) } } }
    let (mut items, mut errs): (Vec<(Item, bool)>, Vec<Diag>) = (vec![], vec![]);
    for i in 0..files.0.len() { if i < n && !take[i] { continue } match parse::parse(&files.0[i].1, i as u32) { Ok(v) => items.extend(v.into_iter().map(|x| (x, i < n))), Err(d) => errs.push(d) } }
    if errs.is_empty() { let user = n as u32..files.0.len() as u32; match crate::expand::expand(items, &mut files) { Ok(items) => { let (p, e) = check::check(items, user); if e.is_empty() { return Ok(lower::lower(&p, &files)) } errs = e } Err(d) => errs.push(d) } }
    errs.sort_by_key(|d| (d.sp.f, d.sp.s)); errs.dedup_by_key(|d| (d.sp.f, d.sp.s, d.code)); Err((files, errs))
}
/// The program for a page: its code, its head (JSON), and the built-in functions it uses.
pub fn pack(mut p: IProg) -> Result<(Vec<u8>, String, Vec<String>), String> {
    let room = |p: &IProg| p.fns.iter().flat_map(|f| f.blocks.iter().flatten()).map(|i| match i { crate::ir::I::Rt(_, _, a, _) | crate::ir::I::New(_, _, _, a) => a.len(), _ => 0 }).max().unwrap_or(0).max(16);
    opt::optimize(&mut p); let keep = opt::used(&p); let (code, used) = wasm::compile(&p, &keep)?; let buf = room(&p); for f in &mut p.fns { f.blocks.clear(); f.name.clear() }
    let names = wasm::names(&used); let head = serde_json::json!({ "names": names, "room": buf, "prog": p }).to_string(); let names = names.iter().map(|n| n.to_string()).collect(); Ok((code, head, names))
}
