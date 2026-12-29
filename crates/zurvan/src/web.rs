//! The runtime inside a web page. The program is a second WebAssembly module that shares our memory; a small script
//! (`web/zurvan.js`) starts both, shows what the program wants and hands in what the visitor does.
#![allow(static_mut_refs)]
use zurvan_core::{each_kid, is_text, plain_kids};
use crate::{ir::*, rt::*, testing, vm, ast::Op};
use serde::Deserialize;
#[link(wasm_import_module = "js")] unsafe extern "C" {
    pub fn js_now() -> f64; pub fn js_random(p: *mut u8, n: usize);
    /// Calls a function of the program.
    fn js_call(f: u32, a: *const u64, n: usize) -> u64;
    /// Asks the page for something; the answer has this many bytes (-1: none) and `js_take` brings it.
    fn js_ask(what: u32, p: *const u8, n: usize) -> isize; fn js_take(p: *mut u8);
}
const PRINT: u32 = 0; const LOG: u32 = 1; const SHOW: u32 = 2; const DRAW: u32 = 3; const STOP: u32 = 4; const PLAY: u32 = 5; const KEEP: u32 = 6; const LOAD: u32 = 7; const FORGET: u32 = 8; const TITLE: u32 = 9; const GO: u32 = 10; const FETCH: u32 = 11; const AFTER: u32 = 12; const COPY: u32 = 13; const TONE: u32 = 14; const JS: u32 = 20; const BACK: u32 = 21;
fn ask(what: u32, s: &[u8]) -> Option<Vec<u8>> { let n = unsafe { js_ask(what, s.as_ptr(), s.len()) }; if n < 0 { return None } let mut v = vec![0; n as usize]; if n > 0 { unsafe { js_take(v.as_mut_ptr()) } } Some(v) }
pub fn print(s: &[u8]) { ask(PRINT, s); }
pub fn log(s: &str) { ask(LOG, s.as_bytes()); }

#[derive(Deserialize)] struct Head { names: Vec<String>, room: usize, prog: IProg }
/// What `App.start` or `Stage.play` keep between two events: the state, how it changes and how it looks.
#[derive(Clone, Copy)] struct Live { state: u64, step: u64, show: u64, event: u32, is_ref: bool, draw: u32 }
struct Page { prog: Box<IProg>, strs: zurvan_core::Fixed, f: Vec<(String, Option<F>)>, buf: Vec<u64>, c: Option<Box<Ctx>>, live: Option<Live>, out: Vec<u8>, /** functions of the program that the page may call */ backs: Vec<Option<u64>> }
static mut PAGE: Option<Page> = None;
fn page() -> &'static mut Page { unsafe { PAGE.as_mut().expect("the program is not loaded") } }
fn c() -> &'static mut Ctx { page().c.as_mut().expect("a task") }
fn call(c: &mut Ctx, f: u32, a: &[u64]) -> u64 { let r = unsafe { js_call(f, a.as_ptr(), a.len()) }; if c.trap != 0 { 0 } else { r } }

#[unsafe(no_mangle)] pub extern "C" fn z_alloc(n: usize) -> *mut u8 { let v = vec![0u8; n.max(1)].into_boxed_slice(); Box::into_raw(v) as *mut u8 }
unsafe fn taken(p: *mut u8, n: usize) -> Vec<u8> { let mut v = unsafe { Vec::from_raw_parts(p, n.max(1), n.max(1)) }; v.truncate(n); v }
/// Takes the head of a program; 1 when it is right.
#[unsafe(no_mangle)] pub extern "C" fn z_load(p: *mut u8, n: usize) -> u32 {
    let Ok(h) = serde_json::from_slice::<Head>(&unsafe { taken(p, n) }) else { return 0 }; let prog = Box::new(h.prog); let strs = zurvan_core::Fixed::new(prog.strs.iter().map(|s| s.as_str()));
    let f = h.names.into_iter().map(|n| { let f = crate::rt::TABLE.iter().find(|x| x.0 == n && !AWAY.contains(&x.0)).map(|x| x.1); (n, f) }).collect(); unsafe { PAGE = Some(Page { prog, strs, f, buf: vec![0; h.room + 1], c: None, live: None, out: vec![], backs: vec![] }) } let g = page(); g.c = Some(Ctx::new(&g.prog, g.strs.all.as_ptr(), call, std::ptr::null())); g.c.as_mut().unwrap().floor = 96 << 10; /* the stack of the runtime ends at address 0 */ unsafe { testing::AT_END = Some(|c| for b in page().backs.iter_mut() { if let Some(f) = b.take() { c.release(f) } }) } 1
}
#[unsafe(no_mangle)] pub extern "C" fn z_ctx() -> *const Ctx { &**page().c.as_ref().unwrap() }
#[unsafe(no_mangle)] pub extern "C" fn z_strs() -> *const u64 { page().strs.all.as_ptr() }
#[unsafe(no_mangle)] pub extern "C" fn z_buf() -> *const u64 { page().buf.as_ptr() }
/// The answer of the last call that has one.
#[unsafe(no_mangle)] pub extern "C" fn z_out() -> *const u8 { page().out.as_ptr() }
fn give(s: String) -> usize { let g = page(); g.out = s.into_bytes(); g.out.len() }

// ---- what the code of the program calls
#[unsafe(no_mangle)] pub extern "C" fn z_rt(f: u32, n: usize, site: u32) -> u64 { let g = page(); let c = c(); c.site = site; let a: Vec<u64>; let mut few = [0u64; 8]; let a = if n <= 8 { few[..n].copy_from_slice(&g.buf[..n]); &few[..n] } else { a = g.buf[..n].to_vec(); &a[..] }; let (name, f) = &g.f[f as usize]; match f { Some(f) => c.native(*f, a), None => c.fail(format!("`{name}` does not work in a web page")) } }
#[unsafe(no_mangle)] pub extern "C" fn z_new(tag: u32, mask: u64, n: usize) -> u64 { c().h.rec(tag, mask, &page().buf[..n]) }
#[unsafe(no_mangle)] pub extern "C" fn z_end(v: u64) { c().h.end(v) }
#[unsafe(no_mangle)] pub extern "C" fn z_uniq(v: u64) -> u64 { c().h.uniq(v) }
#[unsafe(no_mangle)] pub extern "C" fn z_push(l: u64, v: u64) { c().h.push(l, v) }
#[unsafe(no_mangle)] pub extern "C" fn z_rem(a: u64, b: u64) -> u64 { (f64::from_bits(a) % f64::from_bits(b)).to_bits() }
fn kind(k: u32) -> NK { if k == 8 { NK::F } else { NK::I(IK::ALL[k as usize].0) } }
#[unsafe(no_mangle)] pub extern "C" fn z_trap(why: u32, x: u64, y: u64, k: u32, s: u32) { let c = c(); c.site = s; match why { 0 => { vm::out_of_range(c, x, y as usize); } 1 => { c.fail(vm::overflow(IK::ALL[k as usize].0)); } 2 => { c.fail("division by zero"); } _ => { let m = vm::conv(kind(k >> 8), kind(k & 255), x).err().unwrap_or("conversion error".into()); c.fail(m); } } }
#[unsafe(no_mangle)] pub extern "C" fn z_mul(k: u32, x: u64, y: u64, s: u32) -> u64 { match vm::arith(Op::Mul, kind(k), x, y) { Ok(v) => v, Err(m) => { let c = c(); c.site = s; c.fail(m) } } }
#[unsafe(no_mangle)] pub extern "C" fn z_f2i(t: u32, x: u64, s: u32) -> u64 { match vm::conv(NK::F, kind(t), x) { Ok(v) => v, Err(m) => { let c = c(); c.site = s; c.fail(m) } } }

// ---- what the page calls
/// Tells the page why the program stopped; true when it did.
fn stopped() -> bool { let c = c(); c.flush(); if c.trap == 0 { return false } let m = format!("stopped at {}: {}", c.place(), c.msg); ask(STOP, m.as_bytes()); page().live = None; true }
#[unsafe(no_mangle)] pub extern "C" fn z_main() -> i32 {
    let Some(m) = page().prog.main else { return 2 }; let c = c(); let r = call(c, m, &[]); if stopped() { return 101 }
    if heap(r) && tag(r) == 1 { let mut s = String::new(); let e = fields(r)[0]; c.show(&mut s, e, page().prog.error_ty, true); ask(STOP, format!("error: {s}").as_bytes()); return 1 } c.release(r); show(); 0
}
fn show() { let Some(l) = page().live else { return }; let c = c(); let s = call(c, tag(l.show) as u32, &[l.show, l.state]); if stopped() { return } ask(l.draw, raw(s)); c.release(s) }
/// Something happened (JSON): the state changes and is shown again.
#[unsafe(no_mangle)] pub extern "C" fn z_event(p: *mut u8, n: usize) {
    let b = unsafe { taken(p, n) }; let Some(mut l) = page().live else { return }; let c = c(); let e = match serde_json::from_slice(&b).map_err(|e| e.to_string()).and_then(|j| c.decode(&j, l.event)) { Ok(e) => e, Err(m) => { ask(STOP, m.as_bytes()); return } };
    // the state is handed over, so a list that only it holds is changed in place
    let r = call(c, tag(l.step) as u32, &[l.step, l.state, e]); if stopped() { return } if l.is_ref { c.release(l.state) } c.release(e); l.state = r; page().live = Some(l); show()
}
/// The page calls a function of the program with a text and gets one back; -1 when the program stopped.
#[unsafe(no_mangle)] pub extern "C" fn z_back(i: usize, p: *mut u8, n: usize) -> isize {
    let b = unsafe { taken(p, n) }; let Some(Some(f)) = page().backs.get(i).copied() else { return 0 }; let c = c(); if c.trap != 0 { return -1 } let s = c.str(&String::from_utf8_lossy(&b)); dup(f); let r = call(c, tag(f) as u32, &[f, s]); c.release(f);
    // inside another call the one outside tells the page about it
    if c.trap != 0 { return -1 } c.release(s); let t = text(r).to_string(); c.release(r); give(t) as isize
}
/// A callback that ended at the outside: tells the page why, if the program stopped.
#[unsafe(no_mangle)] pub extern "C" fn z_after() -> u32 { stopped() as u32 }
#[unsafe(no_mangle)] pub extern "C" fn z_unback(i: usize) { if let Some(f) = page().backs.get_mut(i).and_then(|b| b.take()) { c().release(f) } }
/// The things of the page (numbers from `FAR` on) that the program can still reach, as JSON. Called when nothing runs.
#[unsafe(no_mangle)] pub extern "C" fn z_held() -> usize {
    const FAR: u64 = 1 << 52; let g = page(); let mut out: Vec<u64> = vec![]; let mut seen = std::collections::HashSet::new(); let mut todo: Vec<u64> = g.backs.iter().flatten().copied().collect(); if let Some(l) = g.live { todo.extend([l.step, l.show]); if l.is_ref { todo.push(l.state) } } let ctx = c(); todo.extend(ctx.prov.iter().flatten());
    let near = |x: u64| (FAR..FAR + (1 << 40)).contains(&x);
    while let Some(v) = todo.pop() {
        if !heap(v) || !seen.insert(v) { continue }
        if is_text(v) { let s = text(v); let mut r = s; while let Some(i) = r.find("id_") { r = &r[i + 3..]; let d: String = r.chars().skip_while(|c| !c.is_ascii_digit()).take_while(|c| c.is_ascii_digit()).take(20).collect(); if let Ok(x) = d.parse() { if near(x) { out.push(x) } } } continue }
        plain_kids(v, |x| if near(x) { out.push(x) }); each_kid(v, |k| todo.push(k))
    }
    out.sort(); out.dedup(); give(serde_json::to_string(&out).unwrap())
}
/// One test; the answer is JSON.
#[unsafe(no_mangle)] pub extern "C" fn z_test(i: usize, runs: u32, seed: u32) -> usize {
    let g = page(); let Some(t) = g.prog.tests.get(i) else { return 0 }; let old = g.c.take().unwrap(); g.c = Some(old); let keep = g.c.as_mut().unwrap(); let r = testing::run_in(keep, t, runs, seed as u64); give(serde_json::json!({ "name": r.name, "ok": r.ok, "message": r.msg, "output": r.output }).to_string())
}

fn live(c: &mut Ctx, a: &[u64], draw: u32) -> u64 { let (s, e) = (a[3 + (draw == DRAW) as usize], a[4 + (draw == DRAW) as usize]); for v in &a[1..3] { dup(*v); } let is_ref = c.ty(s).is_ref(); if is_ref { dup(a[0]); } page().live = Some(Live { state: a[0], show: a[1], step: a[2], event: e as u32, is_ref, draw }); 0 }
fn say(c: &mut Ctx, what: u32, a: &[&str]) -> u64 { let _ = c; ask(what, serde_json::to_string(a).unwrap().as_bytes()); 0 }
pub const TABLE: &[(&str, F)] = &[
    // a page has one thread: the same result, one after the other
    ("List.par_map", |c, a| { let (f, t) = (a[2], a[4]); let l: Vec<u64> = elems(a[0]).collect(); let refs = c.ty(a[3]).is_ref(); let mut out = Vec::with_capacity(l.len()); for x in l { if refs { dup(x); } let v = call(c, tag(f) as u32, &[f, x]); if c.trap != 0 { return 0 } if refs { c.release(x) } out.push(v) } c.typed(t, &out) }),
    ("App.start_", |c, a| live(c, a, SHOW)), ("Stage.play_", |c, a| { ask(PLAY, raw(a[3])); live(c, a, DRAW) }),
    ("Browser.keep", |c, a| say(c, KEEP, &[text(a[0]), text(a[1])])), ("Browser.load", |c, a| match ask(LOAD, raw(a[0])) { Some(v) => { let s = c.str(&String::from_utf8_lossy(&v)); c.some(s, true) } None => 1 }), ("Browser.forget", |c, a| say(c, FORGET, &[text(a[0])])),
    ("Browser.title", |c, a| say(c, TITLE, &[text(a[0])])), ("Browser.go", |c, a| say(c, GO, &[text(a[0])])), ("Browser.fetch", |c, a| say(c, FETCH, &[text(a[0]), text(a[1]), text(a[2]), text(a[3])])), ("Browser.after", |c, a| { let ms = (a[1] as i64).to_string(); say(c, AFTER, &[text(a[0]), &ms]) }),
    ("Browser.copy", |c, a| say(c, COPY, &[text(a[0])])), ("Browser.tone", |c, a| { let (f, s, v) = (f64::from_bits(a[0]).to_string(), f64::from_bits(a[1]).to_string(), f64::from_bits(a[2]).to_string()); say(c, TONE, &[&f, &s, &v, text(a[3])]) }),
    ("Browser.now", |_, _| crate::host::now_ms()),
    ("Js.ask_", |c, a| { let id = (a[1] as i64).to_string(); let v = ask(JS, serde_json::to_string(&[text(a[0]), &id, text(a[2]), text(a[3])]).unwrap().as_bytes()).unwrap_or_default(); if c.trap != 0 { return 0 } c.str(&String::from_utf8_lossy(&v)) }),
    ("Js.back_", |c, a| { let _ = c; dup(a[0]); let b = &mut page().backs; let i = b.iter().position(|x| x.is_none()).unwrap_or(b.len()); if i == b.len() { b.push(Some(a[0])) } else { b[i] = Some(a[0]) } String::from_utf8_lossy(&ask(BACK, i.to_string().as_bytes()).unwrap_or_default()).parse::<i64>().unwrap_or(0) as u64 }),
];
