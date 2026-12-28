//! Work at the same time. Tasks share nothing: values are copied when they go in and when they come out, so two tasks can
//! never spoil each other's data, and a mistake in one ends only that one. Tasks are light (`sched.rs`); only the reference
//! engine gives each a machine thread.
use crate::{rt::*, run::Loaded, sched::{self, Next}, wait::*};
use std::{collections::{BTreeMap, HashMap, VecDeque}, sync::{Arc, LazyLock, Mutex, atomic::{AtomicBool, AtomicI64, AtomicUsize, Ordering::*}}, time::{Duration, Instant}};
const STACK: usize = 8 << 20;
static NEXT: AtomicI64 = AtomicI64::new(1);

/// What `provide` gave, and the limits of a package: a task takes both along.
pub type Prov = Arc<(Vec<(usize, P)>, Vec<u32>)>;
pub fn provided(c: &Ctx) -> Prov { let mut at: HashMap<usize, usize> = HashMap::new(); Arc::new((c.prov_stack.iter().map(|o| { let i = at.entry(*o).or_default(); *i += 1; (*o, c.pack(c.prov[*o][*i - 1])) }).collect(), c.limits.clone())) }
fn child(l: &Loaded, capture: bool, prov: &Prov, stop: &Arc<Stop>) -> Box<Ctx> { let mut c = l.ctx(); c.set_stop(stop.clone()); if capture { c.capture = Some(String::new()) } c.limits = prov.1.clone(); let prov = &prov.0; if !prov.is_empty() { c.prov = vec![vec![]; l.prog.ops.len()] } for (o, p) in prov.iter() { let v = c.h.unpack(p); c.prov[*o].push(v); c.prov_stack.push(*o) } c }
pub fn loaded(c: &Ctx) -> &'static Loaded { unsafe { &*(c.engine as *const Loaded) } }
/// Starts a task that makes the calls `next` asks for. False: this system does not allow one more.
pub fn launch(l: &'static Loaded, capture: bool, prov: Prov, stop: Arc<Stop>, mut next: Next) -> bool {
    if l.code.is_some() { sched::start(Box::new(move || (child(l, capture, &prov, &stop), stop)), next); return true }
    std::thread::Builder::new().stack_size(STACK).spawn(move || { let mut c = child(l, capture, &prov, &stop); c.stack(STACK - (64 << 10)); let _ = c.waker(); let mut r = None; while let Some((f, a)) = next(&mut c, r) { let v = (c.call)(&mut c, f, &a); c.flush(); r = Some(if c.trap != 0 { 0 } else { v }) } }).is_ok()
}

type Out = (Result<P, String>, String);
/// What a call gave, and what it printed.
fn result(c: &mut Ctx, v: u64, plain: bool) -> Out {
    let r = if c.trap != 0 { Err(format!("{} ({})", c.msg, c.place())) } else { let p = if plain { P::Raw(v) } else { c.pack(v) }; c.after(); if c.trap != 0 { Err(c.msg.clone()) } else { if !plain { c.release(v) } Ok(p) } }; c.flush(); (r, c.capture.as_mut().map(std::mem::take).unwrap_or_default())
}
/// Where tasks put their results, and who waits for them.
#[derive(Default)] struct Basket { m: Mutex<(VecDeque<(usize, Out)>, usize, Vec<Waker>)> }
impl Basket {
    fn put(&self, i: usize, o: Out) { let w = { let mut g = self.m.lock().unwrap(); g.0.push_back((i, o)); std::mem::take(&mut g.2) }; w.iter().for_each(|w| w.wake()) }
    /// One worker has nothing left to do.
    fn end(&self) { let w = { let mut g = self.m.lock().unwrap(); g.1 += 1; std::mem::take(&mut g.2) }; w.iter().for_each(|w| w.wake()) }
    /// The next result; when there is none, `w` is woken for it. Also how many workers have ended.
    fn get(&self, w: &Waker) -> (Option<(usize, Out)>, usize) { let mut g = self.m.lock().unwrap(); let r = g.0.pop_front(); if r.is_none() && !g.2.iter().any(|x| x.id == w.id) { g.2.push(w.clone()) } (r, g.1) }
}
/// Tasks that end when nobody waits for them any more.
struct Kids { b: Arc<Basket>, stops: Vec<Arc<Stop>> }
impl Drop for Kids { fn drop(&mut self) { self.stops.iter().for_each(|s| s.set()) } }
const FULL: &str = "this system does not allow another thread";
fn start(c: &mut Ctx, f: u64, plain: bool, b: &Arc<Basket>, i: usize) -> Arc<Stop> {
    let stop = Arc::new(Stop::default()); let (p, b2) = (c.pack(f), b.clone());
    if !launch(loaded(c), c.capture.is_some(), provided(c), stop.clone(), Box::new(move |c, r| match r { None => { let f = c.h.unpack(&p); Some((tag(f) as u32, vec![f])) } Some(v) => { b2.put(i, result(c, v, plain)); None } })) { b.put(i, (Err(FULL.into()), String::new())) } stop
}
fn printed(c: &mut Ctx, s: String) { if let Some(o) = &mut c.capture { o.push_str(&s) } }
fn is_ref(c: &Ctx, t: u64) -> bool { c.prog().types[t as usize].is_ref() }

struct Known { b: Arc<Basket>, stop: Arc<Stop> }
static TASKS: LazyLock<Mutex<HashMap<i64, Arc<Known>>>> = LazyLock::new(Default::default);
/// Somebody waits for a task: when that ends without a result, the task is not needed either.
struct Waits { t: Option<Arc<Known>>, done: bool }
impl Drop for Waits { fn drop(&mut self) { if !self.done { if let Some(t) = &self.t { t.stop.set() } } } }

/// Those who wait at a channel, in the order in which they came; leaving is quick however many there are.
#[derive(Default)] struct Line { by: BTreeMap<u64, Waker>, at: HashMap<u64, u64>, n: u64 }
impl Line {
    fn add(&mut self, w: &Waker) { if !self.at.contains_key(&w.id) { self.n += 1; self.at.insert(w.id, self.n); self.by.insert(self.n, w.clone()); } }
    fn leave(&mut self, id: u64) { if let Some(k) = self.at.remove(&id) { self.by.remove(&k); } }
    fn call(&mut self) -> bool { let Some((_, w)) = self.by.pop_first() else { return false }; self.at.remove(&w.id); w.wake(); true }
}
pub struct Chan { q: VecDeque<P>, cap: usize, closed: bool, takers: Line, givers: Line }
impl Chan {
    /// After every change: whoever can go on now is woken. A taker who found his value elsewhere passes the call on like this.
    fn nudge(&mut self) { if self.closed { while self.takers.call() {} while self.givers.call() {} return } if !self.q.is_empty() { self.takers.call(); } if self.q.len() < self.cap { self.givers.call(); } }
    /// For the web server: the next value, `None` at the end; else `w` is woken when there is something.
    pub fn take(&mut self, w: &Waker) -> Result<Option<P>, ()> { if let Some(p) = self.q.pop_front() { self.nudge(); return Ok(Some(p)) } if self.closed { return Ok(None) } self.takers.add(w); Err(()) }
    /// `Some(false)` when the channel is closed; `None`: full, `w` is woken when there is room.
    pub fn give(&mut self, p: &mut Option<P>, w: &Waker) -> Option<bool> { if self.closed { return Some(false) } if self.q.len() < self.cap { self.q.push_back(p.take()?); self.nudge(); return Some(true) } self.givers.add(w); None }
    /// Never waits: a full channel is closed. False when nobody can get it any more.
    pub fn post(&mut self, p: P) -> bool { if self.closed { return false } if self.q.len() >= self.cap { self.closed = true; self.nudge(); return false } self.q.push_back(p); self.nudge(); true }
    pub fn leave(&mut self, id: u64) { self.takers.leave(id); self.givers.leave(id); self.nudge() }
}
pub fn open(room: usize) -> (i64, Door) { let id = NEXT.fetch_add(1, Relaxed); let d = Arc::new(Mutex::new(Chan { q: VecDeque::new(), cap: room.max(1), closed: false, takers: Line::default(), givers: Line::default() })); CHANS.lock().unwrap().insert(id, d.clone()); (id, d) }
/// Closes a channel; what is still in it can be taken, unless nobody will (`all`).
pub fn shut(id: i64, all: bool) { if let Some(d) = door(id) { let mut g = d.lock().unwrap(); g.closed = true; if all { g.q.clear() } g.nudge(); if g.q.is_empty() { drop(g); CHANS.lock().unwrap().remove(&id); } } }
pub type Door = Arc<Mutex<Chan>>;
static CHANS: LazyLock<Mutex<HashMap<i64, Door>>> = LazyLock::new(Default::default);
pub fn door(id: i64) -> Option<Door> { CHANS.lock().unwrap().get(&id).cloned() }
struct Gives { d: Option<Door>, p: Option<P>, id: u64 } impl Drop for Gives { fn drop(&mut self) { if let Some(d) = &self.d { let mut g = d.lock().unwrap(); g.givers.leave(self.id); g.nudge() } } }
struct Takes { d: Vec<Option<(i64, Door)>>, w: Waker } impl Drop for Takes { fn drop(&mut self) { for (_, d) in self.d.iter().flatten() { let mut g = d.lock().unwrap(); g.takers.leave(self.w.id); g.nudge() } } }
impl Takes {
    /// `Some(None)`: all are closed and empty.
    fn look(&mut self) -> Option<Option<(usize, P)>> {
        let mut open = false; for (i, s) in self.d.iter_mut().enumerate() { let Some((id, d)) = s else { continue }; let mut g = d.lock().unwrap(); if let Some(p) = g.q.pop_front() { g.nudge(); return Some(Some((i, p))) } if g.closed { let id = *id; drop(g); CHANS.lock().unwrap().remove(&id); *s = None } else { g.takers.add(&self.w); open = true } } if open { None } else { Some(None) }
    }
}
fn takes(c: &mut Ctx, ids: Vec<i64>) -> Takes { Takes { d: ids.into_iter().map(|i| door(i).map(|d| (i, d))).collect(), w: c.waker() } }
fn chan(v: u64) -> i64 { fields(v)[0] as i64 }

struct Many { k: Kids, out: Vec<Option<P>>, text: Vec<String>, workers: usize, bad: Option<String> }
pub const TABLE: &[(&str, F)] = &[
    ("List.par_map", |c, a| c.waiting(|c| {
        let n = len(a[0]); let cores = std::thread::available_parallelism().map_or(4, |x| x.get()); let w = if (a[1] as i64) < 1 { cores } else { a[1] as usize }.min(n); let (il, plain) = (c.ty(a[3]).is_ref(), !is_ref(c, a[4]));
        let xs: Arc<Vec<P>> = Arc::new(elems(a[0]).map(|x| if il { c.pack(x) } else { P::Raw(x) }).collect()); let f = Arc::new(c.pack(a[2])); let (at, over) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicBool::new(false))); let mut m = Many { k: Kids { b: Default::default(), stops: vec![] }, out: (0..n).map(|_| None).collect(), text: vec![String::new(); n], workers: w, bad: None }; let prov = provided(c);
        for _ in 0..w {
            let (xs, f, at, over, b, stop) = (xs.clone(), f.clone(), at.clone(), over.clone(), m.k.b.clone(), Arc::new(Stop::default())); m.k.stops.push(stop.clone()); let mut now = (0u64, 0usize, 0u64); // function, place, element
            let ok = launch(loaded(c), c.capture.is_some(), prov.clone(), stop, Box::new(move |c, r| {
                match r { None => now.0 = c.h.unpack(&f), Some(v) => { let o = result(c, v, plain); let bad = o.0.is_err(); if il && !bad { c.release(now.2) } b.put(now.1, o); if bad { over.store(true, SeqCst); b.end(); return None } } }
                let i = at.fetch_add(1, SeqCst); if i >= xs.len() || over.load(SeqCst) { b.end(); return None } now.1 = i; now.2 = c.h.unpack(&xs[i]); Some((tag(now.0) as u32, vec![now.0, now.2]))
            })); if !ok { m.workers -= 1 }
        } if m.workers == 0 && n > 0 { m.bad = Some(FULL.into()) } m
    }, |c, m| {
        let w = c.waker(); let done = loop { let (r, ended) = m.k.b.get(&w); match r { Some((i, (Ok(p), t))) => { m.out[i] = Some(p); m.text[i] = t } Some((_, (Err(e), _))) => { m.bad.get_or_insert(e); } None => break ended } };
        if m.bad.is_none() && done < m.workers { return None } if let Some(e) = m.bad.take() { return Some(c.fail(e)) } for t in std::mem::take(&mut m.text) { printed(c, t) } let l: Vec<u64> = std::mem::take(&mut m.out).into_iter().map(|p| c.h.unpack(&p.unwrap_or(P::Raw(0)))).collect(); Some(c.typed(a[4], &l))
    })),
    ("spawn", |c, a| { let b: Arc<Basket> = Default::default(); let plain = !is_ref(c, a[1]); let stop = start(c, a[0], plain, &b, 0); let id = NEXT.fetch_add(1, Relaxed); TASKS.lock().unwrap().insert(id, Arc::new(Known { b, stop })); c.rec(0, 0, &[id as u64]) }),
    ("Task.wait", |c, a| { let id = fields(a[0])[0] as i64; c.waiting(|_| Waits { t: TASKS.lock().unwrap().get(&id).cloned(), done: false }, |c, s| {
        let w = c.waker(); let known = TASKS.lock().unwrap().contains_key(&id); let Some(t) = s.t.as_ref().filter(|_| known) else { s.done = true; return Some(c.bad("this task was already waited for".into())) };
        let (r, _) = t.b.get(&w); let (_, (r, text)) = r?; s.done = true; TASKS.lock().unwrap().remove(&id); t.b.end(); printed(c, text); Some(match r { Ok(p) => { let v = c.h.unpack(&p); let r = is_ref(c, a[1]); c.ok(v, r) } Err(m) => c.bad(m) }) }) }),
    ("Task.cancel", |_, a| { let t = TASKS.lock().unwrap().get(&(fields(a[0])[0] as i64)).cloned(); if let Some(t) = t { t.stop.set() } 0 }),
    ("race", |c, a| { if len(a[0]) == 0 { return c.fail("race: nothing to run") } c.waiting(|c| { let b: Arc<Basket> = Default::default(); let plain = !is_ref(c, a[1]); let stops = items(a[0]).to_vec().into_iter().enumerate().map(|(i, f)| start(c, f, plain, &b, i)).collect(); (Kids { b, stops }, 0usize) },
        |c, (k, lost)| { let w = c.waker(); loop { match k.b.get(&w).0? { (_, (Ok(p), s)) => { printed(c, s); return Some(c.h.unpack(&p)) } (_, (Err(m), _)) => { *lost += 1; if *lost == k.stops.len() { return Some(c.fail(format!("race: every task stopped, the last one: {m}"))) } } } } }) }),
    ("within", |c, a| c.waiting(|c| { let end = Instant::now() + Duration::from_millis((a[0] as i64).max(0) as u64); let b: Arc<Basket> = Default::default(); let plain = !is_ref(c, a[2]); let s = start(c, a[1], plain, &b, 0); let w = c.waker(); sched::alarm(&w, end); (Kids { b, stops: vec![s] }, end) },
        |c, (k, end)| { let w = c.waker(); match k.b.get(&w).0 { Some((_, (Ok(p), s))) => { printed(c, s); let v = c.h.unpack(&p); let r = is_ref(c, a[2]); Some(c.some(v, r)) } Some((_, (Err(m), _))) => Some(c.fail(m)), None => if Instant::now() >= *end { Some(1) } else { None } } })),
    ("channel", |c, a| { let id = open((a[0] as i64).max(1) as usize).0; c.rec(0, 0, &[id as u64]) }),
    ("Channel.send", |c, a| { let r = is_ref(c, a[2]); c.waiting(|c| Gives { d: door(chan(a[0])), p: Some(if r { c.pack(a[1]) } else { P::Raw(a[1]) }), id: c.waker().id }, |c, s| { let Some(d) = &s.d else { return Some(0) }; let w = c.waker(); let mut g = d.lock().unwrap(); if g.closed { return Some(0) } if g.q.len() < g.cap { g.q.push_back(s.p.take().unwrap()); g.nudge(); return Some(1) } g.givers.add(&w); None }) }),
    ("Channel.receive", |c, a| c.waiting(|c| takes(c, vec![chan(a[0])]), |c, s| Some(match s.look()? { Some((_, p)) => { let v = c.h.unpack(&p); let r = is_ref(c, a[1]); c.some(v, r) } None => 1 }))),
    ("Channel.close", |_, a| { shut(chan(a[0]), false); 0 }),
    // takes from the first channel that has something; nothing is ever taken from the others
    ("Channel.select", |c, a| c.waiting(|c| { let l = items(a[0]).iter().map(|x| chan(*x)).collect(); takes(c, l) }, |c, s| Some(match s.look()? { Some((i, p)) => { let r = is_ref(c, a[1]); let v = c.h.unpack(&p); let x = c.rec(0, (r as u64) << 1, &[i as u64, v]); c.some(x, true) } None => 1 }))),
];
