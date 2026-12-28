//! Loading a project, running it on an engine, and the test runner.
use crate::{ast::Item, check, diag::*, exec, ir::*, lex, lower, opt, parse, rt::*, vm, x64};
use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

macro_rules! libs { ($($n:literal)*) => { &[("std", include_str!("prelude.zur")), $(($n, include_str!(concat!("lib/", $n, ".zur")))),*] } }
/// The standard library, written in Zurvan. The first file is always there, the others when a program uses one of their names.
pub const LIBS: &[(&str, &str)] = libs!["text" "math" "time" "data" "persian" "web" "sys" "ai" "science" "ml" "formats" "site" "game"];
/// Names that a library file declares: types first, then everything callable.
fn exports(src: &str) -> (HashSet<&str>, HashSet<&str>) {
    let (mut t, mut f) = (HashSet::new(), HashSet::new()); let id = |s: &str| s.find(|c: char| !c.is_ascii_alphanumeric() && c != '_').unwrap_or(s.len());
    for l in src.lines() { for k in ["struct ", "enum ", "service "] { if let Some(r) = l.strip_prefix(k) { t.insert(&r[..id(r)]); } } for k in ["fn ", "extern fn ", "const "] { if let Some(r) = l.strip_prefix(k) { f.insert(&r[..id(r)]); } } } (t, f)
}
fn names(src: &str, out: &mut HashSet<String>) { fn go(t: &[lex::Tok], o: &mut HashSet<String>) { for t in t { match &t.t { lex::T::Id(s) => { o.insert(s.clone()); } lex::T::Str(p) => for p in p { if let lex::Part::Ex(t) = p { go(t, o) } }, _ => {} } } } if let Ok(t) = lex::lex(src, 0) { go(&t, out) } }
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Engine { Jit, Vm }

pub fn sources(p: &Path) -> Result<Vec<(String, String)>, String> {
    let mut files = vec![];
    fn walk(d: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> { for e in std::fs::read_dir(d)? { let p = e?.path(); let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned(); if p.is_dir() { if !n.starts_with('.') && n != "target" { walk(&p, out)? } } else if n.ends_with(".zur") { out.push(p) } } Ok(()) }
    if p.is_dir() { walk(p, &mut files).map_err(|e| format!("{}: {e}", p.display()))?; files.sort(); if files.is_empty() { return Err(format!("no .zur files in {}", p.display())) } } else { files.push(p.into()) }
    files.into_iter().map(|f| std::fs::read_to_string(&f).map(|s| (f.display().to_string().replace('\\', "/"), s)).map_err(|e| format!("{}: {e}", f.display()))).collect()
}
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
/// Program plus compiled code; can be shared by many threads, each with its own memory.
pub struct Loaded { pub prog: IProg, pub strs: zurvan_core::Fixed, pub code: Option<exec::Exec> }
unsafe impl Sync for Loaded {} unsafe impl Send for Loaded {}
impl Loaded {
    /// A program whose machine code is there already.
    pub fn ready(prog: IProg, x: exec::Exec) -> Loaded { let strs = zurvan_core::Fixed::new(prog.strs.iter().map(|s| s.as_str())); Loaded { prog, strs, code: Some(x) } }
    pub fn new(mut prog: IProg, e: Engine) -> Result<Loaded, String> { let strs = zurvan_core::Fixed::new(prog.strs.iter().map(|s| s.as_str())); let mut code = None; if e == Engine::Jit { let k = { opt::optimize(&mut prog); opt::used(&prog) }; code = exec::Exec::new(&x64::compile(&prog, &k)?) } Ok(Loaded { prog, strs, code }) }
    pub fn ctx(&self) -> Box<Ctx> { let me = self as *const Loaded as *const (); match &self.code { Some(x) => { let mut c = Ctx::new(&self.prog, self.strs.all.as_ptr(), exec::call, me); c.table = x.table.as_ptr(); c } None => Ctx::new(&self.prog, self.strs.all.as_ptr(), vm::call, me) } }
}
/// Deep programs need a deep stack; small machines and shared hosts may only allow a small one, so ask for less until it works.
pub fn big_stack<R: Send>(f: impl FnOnce(usize) -> R + Send) -> R {
    let f = std::sync::Mutex::new(Some(f)); let f = &f;
    std::thread::scope(|s| {
        for mb in [256usize, 64, 16, 4, 1] { let size = mb << 20; if let Ok(h) = std::thread::Builder::new().stack_size(size).spawn_scoped(s, move || f.lock().unwrap().take().unwrap()(size)) { return h.join().unwrap_or_else(|e| std::panic::resume_unwind(e)) } }
        eprintln!("error: this system does not allow another thread"); std::process::exit(2)
    })
}
pub fn main(l: &Loaded, args: Vec<String>) -> i32 {
    let Some(m) = l.prog.main else { eprintln!("error: there is no `fn main()`"); return 2 };
    big_stack(|size| {
        let mut c = l.ctx(); c.stack(size); c.args = args; let r = (c.call)(&mut c, m, &[]); c.flush();
        if c.trap != 0 { eprintln!("stopped at {}: {}", c.place(), c.msg); return 101 }
        // `main` may fail: Err holds the error
        if heap(r) && tag(r) == 1 { let mut s = String::new(); let e = fields(r)[0]; let t = c.prog().error_ty; c.show(&mut s, e, t, true); eprintln!("error: {s}"); return 1 }
        c.release(r); if std::env::var_os("ZURVAN_LEAKS").is_some() { eprintln!("objects left: {}", c.leaked()) } 0
    })
}

pub struct TestResult { pub name: String, pub at: String, pub ok: bool, pub msg: String, pub output: String, pub cached: bool, pub runs: u32 }
/// Everything a test can reach, as one fingerprint: if it did not change, neither did the result.
fn print_of(p: &IProg, t: &ITest) -> String {
    use sha2::Digest; let (mut seen, mut todo, mut h) = (HashMap::new(), vec![t.f], sha2::Sha256::new()); h.update(env!("CARGO_PKG_VERSION")); h.update(format!("{:?}{:?}", t.params, t.name)); let mut tys = vec![];
    while let Some(f) = todo.pop() {
        if seen.contains_key(&f) { continue } let me = seen.len(); seen.insert(f, me);
        for i in p.fns[f as usize].blocks.iter().flatten() {
            // numbers of functions, texts and places shift when other code changes; hash what they mean instead
            match i { I::Call(d, f, a) => { h.update(format!("call {d} {a:?} {}", p.fns[*f as usize].name)); todo.push(*f) } I::New(d, f, m, a) if p.fns.get(*f as usize).is_some_and(|x| x.closure) => { h.update(format!("fn {d} {m} {a:?}")); todo.push(*f) } I::Str(d, s) => h.update(format!("str {d} {:?}", p.strs[*s as usize])),
                I::Rt(d, f, a, s) => h.update(format!("rt {d} {} {a:?} {}", TABLE[*f as usize].0, p.sites.get(*s as usize).map_or("", |s| s))), I::Const(d, v) => { h.update(format!("k {d} {v}")); if (*v as usize) < p.types.len() && *v >= 0 { tys.push(*v as usize) } } i => h.update(format!("{i:?}")) }
        }
    }
    let mut ts = vec![false; p.types.len()]; tys.extend(t.params.iter().map(|x| x.0 as usize)); while let Some(t) = tys.pop() { if std::mem::replace(&mut ts[t], true) { continue } h.update(format!("{t}{:?}", p.types[t])); match &p.types[t] { RT::List(a) => tys.push(*a as usize), RT::Map(a, b) => tys.extend([*a as usize, *b as usize]), RT::Adt { vars, .. } => tys.extend(vars.iter().flat_map(|v| v.1.iter().map(|f| f.1 as usize))), _ => {} } }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}
fn once(c: &mut Ctx, t: &ITest, tape: &mut Tape) -> Result<(), String> {
    c.reset(); c.capture = Some(String::new()); tape.i = 0; let a: Vec<u64> = t.params.iter().map(|(ty, r)| c.gen_value(*ty, *r, tape, 0)).collect();
    let r = (c.call)(c, t.f, &a); if c.trap != 0 { return Err(if c.msg == "%assume" { "%assume".into() } else { format!("{} ({})", c.msg, c.place()) }) }
    if heap(r) && tag(r) == 1 { let mut s = String::new(); let (e, ty) = (fields(r)[0], c.prog().error_ty); c.show(&mut s, e, ty, true); return Err(format!("the test failed with an error: {s}")) }
    c.release(r); for (v, (ty, _)) in a.iter().zip(&t.params) { if c.prog().types[*ty as usize].is_ref() { c.release(*v) } }
    if c.leaked() != 0 { return Err(format!("internal error: {} objects were not freed", c.leaked())) } Ok(())
}
pub fn run_test(l: &Loaded, t: &ITest, runs: u32, seed: u64) -> TestResult {
    big_stack(|size| {
        let mut c = l.ctx(); c.stack(size); let mut res = TestResult { name: t.name.clone(), at: t.at.clone(), ok: true, msg: String::new(), output: String::new(), cached: false, runs: 0 };
        let (mut skipped, n) = (0, if t.params.is_empty() { 1 } else { runs });
        while res.runs < n {
            let mut tape = Tape { v: vec![], i: 0, rng: (seed + res.runs as u64 + skipped as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15) | 1 };
            match once(&mut c, t, &mut tape) {
                Ok(()) => res.runs += 1,
                Err(m) if m == "%assume" => { skipped += 1; if skipped > runs * 50 { res.ok = false; res.msg = "`assume` rejected almost every generated value".into(); break } }
                Err(m) => {
                    res.runs += 1; res.ok = false; res.msg = m; let used = tape.i;
                    if !t.params.is_empty() {
                        // shrink: shorter tapes and smaller numbers that still fail
                        let mut best = tape.v[..used].to_vec(); let mut left = 3000; let mut again = true;
                        let mut attempt = |v: Vec<u64>, best: &mut Vec<u64>, left: &mut i32, c: &mut Ctx| { if *left <= 0 || v == *best { return false } *left -= 1; let mut tp = Tape { v, i: 0, rng: 0 }; match once(c, t, &mut tp) { Err(m) if m != "%assume" => { let mut n = tp.v; n.truncate(tp.i); if n.len() < best.len() || n.len() == best.len() && n < *best { *best = n; res.msg = m; true } else { false } } _ => false } };
                        while again && left > 0 {
                            again = false; let mut w = best.len().max(1);
                            while w > 0 { let mut i = 0; while i + w <= best.len() { let mut v = best.clone(); v.drain(i..i + w); if attempt(v, &mut best, &mut left, &mut c) { again = true } else { i += w } } w /= 2 }
                            for i in 0..best.len() { if i >= best.len() { break } let mut v = best.clone(); v[i] = 0; if attempt(v, &mut best, &mut left, &mut c) { again = true; continue }
                                // the low bits choose the kind of value, so shrink the rest and the kind separately
                                for sh in [4u32, 3, 0] { if i >= best.len() { break } let low = best[i] & ((1 << sh) - 1); let (mut lo, mut hi) = (0u64, best[i] >> sh); while lo < hi { let mid = lo + (hi - lo) / 2; let mut v = best.clone(); if i >= v.len() { break } v[i] = mid << sh | low; if attempt(v, &mut best, &mut left, &mut c) { again = true; hi = mid } else { lo = mid + 1 } } for k in 0..low { let mut v = best.clone(); if i >= v.len() { break } v[i] = v[i] >> sh << sh | k; if attempt(v, &mut best, &mut left, &mut c) { again = true; break } } } }
                        }
                        c.reset(); let mut tp = Tape { v: best, i: 0, rng: 0 }; let mut s = String::new(); for (i, (ty, r)) in t.params.iter().enumerate() { let v = c.gen_value(*ty, *r, &mut tp, 0); s.push_str(if i > 0 { ", " } else { "" }); c.show(&mut s, v, *ty, false) }
                        res.msg = format!("{}\n    smallest input that fails: ({s})", res.msg);
                    }
                    break;
                }
            }
        }
        res.output = c.capture.take().unwrap_or_default(); res
    })
}
pub fn cache_dir() -> PathBuf { std::env::var_os("ZURVAN_CACHE").map(PathBuf::from).or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("zurvan"))).or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache/zurvan"))).unwrap_or_else(std::env::temp_dir) }
pub fn tests(l: &Loaded, only: Option<&str>, runs: u32, seed: u64, cache: bool) -> Vec<TestResult> {
    let dir = cache_dir().join("tests"); let _ = std::fs::create_dir_all(&dir); let mut out = vec![];
    for t in l.prog.tests.iter().filter(|t| only.is_none_or(|o| t.name.contains(o))) {
        let f = dir.join(format!("{}-{runs}-{seed}", print_of(&l.prog, t))); if cache && !t.real && f.exists() { out.push(TestResult { name: t.name.clone(), at: t.at.clone(), ok: true, msg: String::new(), output: String::new(), cached: true, runs: 0 }); continue }
        let r = run_test(l, t, runs, seed); if cache && r.ok && !t.real { let _ = std::fs::write(&f, b""); } out.push(r)
    }
    out
}
