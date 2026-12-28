//! Loading a project, running it on an engine, and the test runner.
use crate::{exec, ir::*, opt, rt::*, testing::{TestResult, run_test}, vm, x64};
use std::{collections::HashMap, path::{Path, PathBuf}};

pub use crate::front::{LIBS, compile, compile_with};
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Engine { Jit, Vm }

pub fn sources(p: &Path) -> Result<Vec<(String, String)>, String> {
    let mut files = vec![];
    fn walk(d: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> { for e in std::fs::read_dir(d)? { let p = e?.path(); let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned(); if p.is_dir() { if !n.starts_with('.') && n != "target" { walk(&p, out)? } } else if n.ends_with(".zur") { out.push(p) } } Ok(()) }
    if p.is_dir() { walk(p, &mut files).map_err(|e| format!("{}: {e}", p.display()))?; files.sort(); if files.is_empty() { return Err(format!("no .zur files in {}", p.display())) } } else { files.push(p.into()) }
    files.into_iter().map(|f| std::fs::read_to_string(&f).map(|s| (f.display().to_string().replace('\\', "/"), s)).map_err(|e| format!("{}: {e}", f.display()))).collect()
}
/// Program plus compiled code; can be shared by many threads, each with its own memory.
pub struct Loaded { pub prog: IProg, pub strs: zurvan_core::Fixed, pub code: Option<exec::Exec> }
unsafe impl Sync for Loaded {} unsafe impl Send for Loaded {}
impl Loaded {
    /// A program whose machine code is there already.
    pub fn ready(prog: IProg, x: exec::Exec) -> Loaded { let strs = zurvan_core::Fixed::new(prog.strs.iter().map(|s| s.as_str())); Loaded { prog, strs, code: Some(x) } }
    pub fn new(mut prog: IProg, e: Engine) -> Result<Loaded, String> { let strs = zurvan_core::Fixed::new(prog.strs.iter().map(|s| s.as_str())); let mut code = None; if e == Engine::Jit { let k = { opt::optimize(&mut prog); opt::used(&prog) }; code = exec::Exec::new(&x64::compile(&prog, &k)?) } Ok(Loaded { prog, strs, code }) }
    pub fn ctx(&self) -> Box<Ctx> { let me = self as *const Loaded as *const (); match &self.code { Some(x) => { let mut c = Ctx::new(&self.prog, self.strs.all.as_ptr(), exec::call, me); x.equip(&mut c); c } None => Ctx::new(&self.prog, self.strs.all.as_ptr(), vm::call, me) } }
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
pub fn cache_dir() -> PathBuf { std::env::var_os("ZURVAN_CACHE").map(PathBuf::from).or_else(|| std::env::var_os("LOCALAPPDATA").map(|p| PathBuf::from(p).join("zurvan"))).or_else(|| std::env::var_os("HOME").map(|p| PathBuf::from(p).join(".cache/zurvan"))).unwrap_or_else(std::env::temp_dir) }
pub fn tests(l: &Loaded, only: Option<&str>, runs: u32, seed: u64, cache: bool) -> Vec<TestResult> {
    let dir = cache_dir().join("tests"); let _ = std::fs::create_dir_all(&dir); let mut out = vec![];
    for t in l.prog.tests.iter().filter(|t| only.is_none_or(|o| t.name.contains(o))) {
        let f = dir.join(format!("{}-{runs}-{seed}", print_of(&l.prog, t))); if cache && !t.real && f.exists() { out.push(TestResult { name: t.name.clone(), at: t.at.clone(), ok: true, msg: String::new(), output: String::new(), cached: true, runs: 0 }); continue }
        let r = big_stack(|size| { let mut c = l.ctx(); c.stack(size); run_test(c, t, runs, seed) }); if cache && r.ok && !t.real { let _ = std::fs::write(&f, b""); } out.push(r)
    }
    out
}
