//! Work at the same time. Tasks share nothing: values are copied when they go in and when they come out,
//! so two tasks can never spoil each other's data, and a mistake in one ends only that one.
use crate::{rt::*, run::Loaded};
use std::{collections::{HashMap, VecDeque}, sync::{Arc, Condvar, LazyLock, Mutex, atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::*}, mpsc}, time::{Duration, Instant}};
const STACK: usize = 8 << 20;
static NEXT: AtomicI64 = AtomicI64::new(1);

/// A value outside of any memory.
pub enum P { Raw(u64), Rec(u32, u64, Vec<P>), List(bool, Vec<P>), Str(Vec<u8>), Map(bool, bool, Vec<(K, P)>) }
pub fn pack(c: &Ctx, v: u64) -> P {
    if !heap(v) || c.low() { return P::Raw(if heap(v) { 0 } else { v }) } let o = unsafe { &*(v as *const Obj) };
    let one = |x: &u64, r: bool| if r { pack(c, *x) } else { P::Raw(*x) };
    match o.kind { REC => P::Rec(o.tag, o.mask, fields(v).iter().enumerate().map(|(i, x)| one(x, o.mask >> i & 1 == 1)).collect()), LIST => P::List(o.mask != 0, items(v).iter().map(|x| one(x, o.mask != 0)).collect()), STR => P::Str(raw(v).to_vec()), _ => P::Map(o.tag != 0, o.mask != 0, map(v).iter().map(|(k, x)| (k.clone(), one(x, o.mask != 0))).collect()) }
}
pub fn unpack(c: &mut Ctx, p: &P) -> u64 {
    match p { P::Raw(v) => *v, P::Rec(t, m, f) => { let f: Vec<u64> = f.iter().map(|x| unpack(c, x)).collect(); c.rec(*t, *m, &f) } P::List(r, l) => { let l = l.iter().map(|x| unpack(c, x)).collect(); c.list(*r, l) } P::Str(s) => c.bytes(s.clone()), P::Map(s, r, m) => { let m = m.iter().map(|(k, x)| (k.clone(), unpack(c, x))).collect(); c.map(*s, *r, m) } }
}
type Prov = Vec<(usize, P)>;
fn provided(c: &Ctx) -> Prov { let mut at: HashMap<usize, usize> = HashMap::new(); c.prov_stack.iter().map(|o| { let i = at.entry(*o).or_default(); *i += 1; (*o, pack(c, c.prov[*o][*i - 1])) }).collect() }
fn child(l: &Loaded, capture: bool, prov: &Prov, cancel: Arc<AtomicBool>) -> Box<Ctx> { let mut c = l.ctx(); c.cancel = cancel; if capture { c.capture = Some(String::new()) } for (o, p) in prov { let v = unpack(&mut c, p); c.prov[*o].push(v); c.prov_stack.push(*o) } c }
fn loaded(c: &Ctx) -> &'static Loaded { unsafe { &*(c.engine as *const Loaded) } }
fn run(c: &mut Ctx, f: u64, a: &[u64]) -> Result<P, String> { let mut v = vec![f]; v.extend(a); let r = (c.call)(c, tag(f) as u32, &v); if c.trap != 0 { return Err(format!("{} ({})", c.msg, c.place())) } let p = pack_ty(c, r); c.after(); if c.trap != 0 { return Err(c.msg.clone()) } if !c.plain { c.release(r) } Ok(p) }
// whether a result is a pointer is known from its type; the caller passes it along
fn pack_ty(c: &Ctx, r: u64) -> P { if c.plain { P::Raw(r) } else { pack(c, r) } }

type Out = (Result<P, String>, String);
struct Task { rx: Mutex<Option<mpsc::Receiver<Out>>>, cancel: Arc<AtomicBool> }
static TASKS: LazyLock<Mutex<HashMap<i64, Arc<Task>>>> = LazyLock::new(Default::default);
fn start(c: &mut Ctx, f: u64, plain: bool, tx: mpsc::Sender<Out>) -> Arc<AtomicBool> {
    let (l, p, prov, cap) = (loaded(c), pack(c, f), provided(c), c.capture.is_some()); let cancel = Arc::new(AtomicBool::new(false)); let k = cancel.clone(); let t2 = tx.clone();
    let r = std::thread::Builder::new().stack_size(STACK).spawn(move || { let mut c = child(l, cap, &prov, k); c.stack(STACK - (64 << 10)); c.plain = plain; let f = unpack(&mut c, &p); let r = run(&mut c, f, &[]); c.flush(); let _ = tx.send((r, c.capture.take().unwrap_or_default())); });
    if r.is_err() { let _ = t2.send((Err("this system does not allow another thread".into()), String::new())); } cancel
}
fn printed(c: &mut Ctx, s: String) { if let Some(o) = &mut c.capture { o.push_str(&s) } }

struct Chan { q: VecDeque<P>, cap: usize, closed: bool }
static CHANS: LazyLock<Mutex<HashMap<i64, Chan>>> = LazyLock::new(Default::default);
static BELL: Condvar = Condvar::new();
/// Waits until `f` gives something; ends early when the task is cancelled.
fn wait<T>(c: &mut Ctx, mut f: impl FnMut(&mut HashMap<i64, Chan>) -> Option<T>) -> Option<T> { let mut g = CHANS.lock().unwrap(); loop { if let Some(r) = f(&mut g) { BELL.notify_all(); return Some(r) } if c.cancel.load(Relaxed) { return None } g = BELL.wait_timeout(g, Duration::from_millis(100)).unwrap().0 } }
fn chan(v: u64) -> i64 { fields(v)[0] as i64 }
fn is_ref(c: &Ctx, t: u64) -> bool { c.prog().types[t as usize].is_ref() }
fn pull(g: &mut HashMap<i64, Chan>, id: i64) -> Option<Option<P>> { let Some(h) = g.get_mut(&id) else { return Some(None) }; if let Some(p) = h.q.pop_front() { return Some(Some(p)) } if h.closed { g.remove(&id); return Some(None) } None }

pub const TABLE: &[(&str, F)] = &[
    ("List.par_map", |c, a| {
        let n = items(a[0]).len(); let cores = std::thread::available_parallelism().map_or(4, |x| x.get()); let w = if (a[1] as i64) < 1 { cores } else { a[1] as usize }.min(n);
        let (il, plain) = (c.ty(a[3]).is_ref(), !is_ref(c, a[4])); let (f, prov, l, cap) = (pack(c, a[2]), provided(c), loaded(c), c.capture.is_some()); let (next, stop) = (AtomicUsize::new(0), c.cancel.clone()); let bad = Mutex::new(None::<String>); let failed = AtomicBool::new(false);
        let xs: Vec<P> = items(a[0]).iter().map(|x| if il { pack(c, *x) } else { P::Raw(*x) }).collect(); let mut out: Vec<Option<P>> = (0..n).map(|_| None).collect(); let mut text = vec![String::new(); n];
        std::thread::scope(|s| {
            let hs: Vec<_> = (0..w).filter_map(|_| std::thread::Builder::new().stack_size(STACK).spawn_scoped(s, || { let mut c = child(l, cap, &prov, stop.clone()); c.stack(STACK - (64 << 10)); c.plain = plain; let f = unpack(&mut c, &f); let mut got = vec![];
                loop { let i = next.fetch_add(1, SeqCst); if i >= n || failed.load(Relaxed) { break } let x = unpack(&mut c, &xs[i]); match run(&mut c, f, &[x]) { Ok(p) => got.push((i, p, c.capture.as_mut().map(std::mem::take).unwrap_or_default())), Err(m) => { failed.store(true, Relaxed); bad.lock().unwrap().get_or_insert(m); break } } if il { c.release(x) } } c.flush(); got }).ok()).collect();
            if hs.is_empty() && n > 0 { *bad.lock().unwrap() = Some("this system does not allow another thread".into()) }
            for h in hs { for (i, p, t) in h.join().unwrap_or_default() { out[i] = Some(p); text[i] = t } }
        });
        for t in text { printed(c, t) } if let Some(m) = bad.into_inner().unwrap() { return c.fail(m) } let l = out.into_iter().map(|p| unpack(c, &p.unwrap_or(P::Raw(0)))).collect(); c.list(!plain, l)
    }),
    ("spawn", |c, a| { let (tx, rx) = mpsc::channel(); let plain = !is_ref(c, a[1]); let cancel = start(c, a[0], plain, tx); let id = NEXT.fetch_add(1, Relaxed); TASKS.lock().unwrap().insert(id, Arc::new(Task { rx: Mutex::new(Some(rx)), cancel })); c.rec(0, 0, &[id as u64]) }),
    ("Task.wait", |c, a| { let id = fields(a[0])[0] as i64; let t = TASKS.lock().unwrap().remove(&id); let Some(rx) = t.as_ref().and_then(|t| t.rx.lock().unwrap().take()) else { return c.bad("this task was already waited for".into()) };
        loop { match rx.recv_timeout(Duration::from_millis(100)) { Ok((r, s)) => { printed(c, s); return match r { Ok(p) => { let v = unpack(c, &p); let r = is_ref(c, a[1]); c.ok(v, r) } Err(m) => c.bad(m) } } Err(mpsc::RecvTimeoutError::Disconnected) => return c.bad("the task ended without a result".into()), _ => if c.cancel.load(Relaxed) { t.unwrap().cancel.store(true, Relaxed); return c.fail("cancelled") } } } }),
    ("Task.cancel", |_, a| { if let Some(t) = TASKS.lock().unwrap().get(&(fields(a[0])[0] as i64)) { t.cancel.store(true, Relaxed) } 0 }),
    ("race", |c, a| { let fs = items(a[0]).to_vec(); if fs.is_empty() { return c.fail("race: nothing to run") } let (tx, rx) = mpsc::channel(); let plain = !is_ref(c, a[1]); let ks: Vec<_> = fs.iter().map(|f| start(c, *f, plain, tx.clone())).collect(); drop(tx); let mut last = String::new();
        let r = loop { match rx.recv_timeout(Duration::from_millis(100)) { Ok((Ok(p), s)) => { printed(c, s); break unpack(c, &p) } Ok((Err(m), _)) => last = m, Err(mpsc::RecvTimeoutError::Disconnected) => break c.fail(format!("race: every task stopped, the last one: {last}")), _ => if c.cancel.load(Relaxed) { break c.fail("cancelled") } } }; ks.iter().for_each(|k| k.store(true, Relaxed)); r }),
    ("within", |c, a| { let (tx, rx) = mpsc::channel(); let r = is_ref(c, a[2]); let k = start(c, a[1], !r, tx); let end = Instant::now() + Duration::from_millis((a[0] as i64).max(0) as u64);
        loop { let left = end.saturating_duration_since(Instant::now()).min(Duration::from_millis(100)); match rx.recv_timeout(left) { Ok((Ok(p), s)) => { printed(c, s); let v = unpack(c, &p); return c.some(v, r) } Ok((Err(m), _)) => return c.fail(m), Err(_) if Instant::now() >= end || c.cancel.load(Relaxed) => { k.store(true, Relaxed); return 1 } _ => {} } } }),
    ("channel", |c, a| { let id = NEXT.fetch_add(1, Relaxed); CHANS.lock().unwrap().insert(id, Chan { q: VecDeque::new(), cap: (a[0] as i64).max(1) as usize, closed: false }); c.rec(0, 0, &[id as u64]) }),
    ("Channel.send", |c, a| { let id = chan(a[0]); let mut p = Some(if is_ref(c, a[2]) { pack(c, a[1]) } else { P::Raw(a[1]) }); wait(c, |g| match g.get_mut(&id) { None => Some(0), Some(h) if h.closed => Some(0), Some(h) if h.q.len() < h.cap => { h.q.push_back(p.take().unwrap()); Some(1) } _ => None }).unwrap_or(0) }),
    ("Channel.receive", |c, a| { let id = chan(a[0]); match wait(c, |g| pull(g, id)).flatten() { Some(p) => { let v = unpack(c, &p); let r = is_ref(c, a[1]); c.some(v, r) } None => 1 } }),
    ("Channel.close", |_, a| { let mut g = CHANS.lock().unwrap(); let id = chan(a[0]); if let Some(h) = g.get_mut(&id) { h.closed = true; if h.q.is_empty() { g.remove(&id); } } BELL.notify_all(); 0 }),
    // takes from the first channel that has something; nothing is ever taken from the others
    ("Channel.select", |c, a| { let ids: Vec<i64> = items(a[0]).iter().map(|x| chan(*x)).collect(); let r = is_ref(c, a[1]); let got = wait(c, |g| { let mut open = false; for (i, id) in ids.iter().enumerate() { match pull(g, *id) { Some(Some(p)) => return Some(Some((i, p))), Some(None) => {} None => open = true } } if open { None } else { Some(None) } }).flatten(); match got { Some((i, p)) => { let v = unpack(c, &p); let x = c.rec(0, (r as u64) << 1, &[i as u64, v]); c.some(x, true) } None => 1 } }),
];
