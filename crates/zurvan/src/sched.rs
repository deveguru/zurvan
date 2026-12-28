//! Light tasks. A task has a small stack of its own and runs on one of a few machine threads; while it waits it costs only
//! memory. Only code of the program runs on the small stack: every built-in function runs on the big stack of the thread.
//! A task that calculates for long is interrupted when others are waiting.
use crate::{exec, rt::Ctx, stacks::Stack, wait::*};
use std::{cell::UnsafeCell, collections::{BinaryHeap, VecDeque}, sync::{Arc, Condvar, LazyLock, Mutex, Weak, atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering::*}}, time::{Duration, Instant}};

/// Gives the task its next call (function, arguments) after the result of the last one; `None` ends it.
pub type Next = Box<dyn FnMut(&mut Ctx, Option<u64>) -> Option<(u32, Vec<u64>)> + Send>;
type Make = Box<dyn FnOnce() -> (Box<Ctx>, Arc<Stop>) + Send>;
struct Body { make: Option<Make>, next: Next, run: Option<(Box<Ctx>, Stack, Arc<Stop>)> }
pub struct Light { state: AtomicU8, body: UnsafeCell<Body> }
// only the thread that took a task out of the queue touches its body
unsafe impl Send for Light {} unsafe impl Sync for Light {}
const READY: u8 = 0; const RUNNING: u8 = 1; const PARKED: u8 = 2; const WOKEN: u8 = 3; const OVER: u8 = 4;
impl Sleeper for Light { fn wake(self: Arc<Self>) { loop { match self.state.load(SeqCst) { RUNNING => if self.state.compare_exchange(RUNNING, WOKEN, SeqCst, SeqCst).is_ok() { return }, PARKED => if self.state.compare_exchange(PARKED, READY, SeqCst, SeqCst).is_ok() { return S.push(self) }, _ => return } } } }

const SLICE: Duration = Duration::from_millis(4);
#[derive(Default)] struct Queue { ready: VecDeque<Arc<Light>>, /** interrupted in a long calculation: they come after those that are new or have waited, but not never */ tired: VecDeque<Arc<Light>>, turns: u64, idle: usize, /** called, but not awake yet: whoever is called is no longer idle, or a second task would rely on him too */ calls: usize, workers: usize }
struct Seat { since: AtomicU64, stop: Mutex<Option<Arc<Stop>>> }
struct Sched { q: Mutex<Queue>, bell: Condvar, seats: Vec<Seat>, t0: Instant, clock: Mutex<Clock>, tick: Condvar, busy: AtomicBool }
#[derive(Default)] struct Clock { list: BinaryHeap<Alarm>, n: u64, on: bool }
struct Alarm { at: Instant, n: u64, who: Weak<dyn Sleeper> }
impl PartialEq for Alarm { fn eq(&self, o: &Self) -> bool { self.n == o.n } } impl Eq for Alarm {} impl PartialOrd for Alarm { fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(o)) } } impl Ord for Alarm { fn cmp(&self, o: &Self) -> std::cmp::Ordering { (o.at, o.n).cmp(&(self.at, self.n)) } }
static S: LazyLock<Sched> = LazyLock::new(|| { let n = std::env::var("ZURVAN_CORES").ok().and_then(|v| v.parse().ok()).unwrap_or_else(|| std::thread::available_parallelism().map_or(4, |n| n.get())).clamp(1, 256); Sched { q: Default::default(), bell: Condvar::new(), seats: (0..n).map(|_| Seat { since: AtomicU64::new(0), stop: Mutex::new(None) }).collect(), t0: Instant::now(), clock: Default::default(), tick: Condvar::new(), busy: AtomicBool::new(false) } });

impl Queue {
    fn next(&mut self) -> Option<Arc<Light>> { self.turns += 1; if self.turns % 8 == 0 { self.tired.pop_front().or_else(|| self.ready.pop_front()) } else { self.ready.pop_front().or_else(|| self.tired.pop_front()) } }
    fn none(&self) -> bool { self.ready.is_empty() && self.tired.is_empty() }
}
impl Sched {
    fn push(&'static self, t: Arc<Light>) { self.queue(t, false) }
    fn queue(&'static self, t: Arc<Light>, tired: bool) {
        let mut q = self.q.lock().unwrap(); if tired { q.tired.push_back(t) } else { q.ready.push_back(t) }
        if q.idle > 0 { q.idle -= 1; q.calls += 1; self.bell.notify_one(); return }
        if q.workers < self.seats.len() { let i = q.workers; q.workers += 1; if std::thread::Builder::new().stack_size(BIG).spawn(move || self.work(i)).is_ok() { return } q.workers -= 1 }
        let none = q.workers == 0; drop(q);
        if none { // this system does not allow one more thread: this one does the work
            self.q.lock().unwrap().workers = 1; self.work_until_empty(0); self.q.lock().unwrap().workers = 0; return }
        if !self.busy.swap(true, SeqCst) { let g = self.clock.lock().unwrap(); self.start_clock(g); self.tick.notify_one() }
    }
    fn work(&'static self, i: usize) { loop { let t = { let mut q = self.q.lock().unwrap(); loop { if let Some(t) = q.next() { break t } q.idle += 1; while q.calls == 0 { q = self.bell.wait(q).unwrap() } q.calls -= 1 } }; self.turn(i, t) } }
    fn work_until_empty(&'static self, i: usize) { loop { let Some(t) = ({ let mut q = self.q.lock().unwrap(); q.next() }) else { return }; self.turn(i, t) } }
    /// One turn of a task: until it waits, ends, or has had its time.
    fn turn(&'static self, i: usize, t: Arc<Light>) {
        t.state.store(RUNNING, SeqCst); let b = unsafe { &mut *t.body.get() };
        if let Some(m) = b.make.take() {
            let Some(s) = Stack::new() else { // no memory for one more stack: wait for one that ends
                b.make = Some(m); t.state.store(READY, SeqCst); std::thread::sleep(Duration::from_millis(1)); return self.push(t) };
            let (mut c, stop) = m(); c.waker = Some(Waker::new(t.clone())); stop.join(&c, c.waker.clone().unwrap()); exec::small(&mut c, &s); b.run = Some((c, s, stop)); let c = &mut b.run.as_mut().unwrap().0;
            match (b.next)(c, None) { Some((f, a)) => exec::aim(c, f, &a), None => return self.end(t) }
        }
        let (c, small, stop) = b.run.as_mut().unwrap(); c.stack = small as *const Stack as *const (); let seat = &self.seats[i]; *seat.stop.lock().unwrap() = Some(stop.clone()); seat.since.store(self.t0.elapsed().as_millis() as u64 + 1, SeqCst); c.native_floor = crate::rt::here() - BIG as u64 + (256 << 10);
        let over = loop {
            exec::resume(c); match std::mem::replace(&mut c.parked, RUNS) {
                DONE => { let r = c.result; c.flush(); match (b.next)(c, Some(if c.trap != 0 { 0 } else { r })) { Some((f, a)) => exec::aim(c, f, &a), None => break DONE } } w => { c.flush(); break w }
            }
        };
        seat.since.store(0, SeqCst); *seat.stop.lock().unwrap() = None;
        match over { DONE => self.end(t), ROOM => { t.state.store(READY, SeqCst); self.queue(t, true) } _ => if t.state.compare_exchange(RUNNING, PARKED, SeqCst, SeqCst).is_err() { t.state.store(READY, SeqCst); self.push(t) } }
    }
    fn end(&self, t: Arc<Light>) { t.state.store(OVER, SeqCst); let b = unsafe { &mut *t.body.get() }; if let Some((c, s, stop)) = b.run.take() { stop.leave(&c); drop(c); drop(s) } b.next = Box::new(|_, _| None); }

    fn start_clock(&'static self, mut g: std::sync::MutexGuard<Clock>) { if !g.on { g.on = std::thread::Builder::new().stack_size(256 << 10).spawn(move || self.clock()).is_ok() } }
    /// Wakes tasks at their time, and interrupts long calculations while others wait for a place.
    fn clock(&'static self) {
        let mut g = self.clock.lock().unwrap();
        loop {
            let now = Instant::now(); let mut due = vec![]; while g.list.peek().is_some_and(|a| a.at <= now) { due.push(g.list.pop().unwrap().who) }
            if !due.is_empty() { drop(g); for w in due { if let Some(w) = w.upgrade() { w.wake() } } g = self.clock.lock().unwrap(); continue }
            let wait = g.list.peek().map_or(Duration::from_secs(3600), |a| a.at - now);
            if self.busy.load(SeqCst) {
                if self.q.lock().unwrap().none() { self.busy.store(false, SeqCst); if !self.q.lock().unwrap().none() { self.busy.store(true, SeqCst) } }
                else { let t = self.t0.elapsed().as_millis() as u64 + 1; for s in &self.seats { let b = s.since.load(SeqCst); if b != 0 && t - b.min(t) >= SLICE.as_millis() as u64 { if let Some(s) = &*s.stop.lock().unwrap() { s.poke() } } } }
                // waiting for a bell is only as exact as the clock of the system, 16 ms on Windows; sleeping is exact
                if self.busy.load(SeqCst) { drop(g); std::thread::sleep(wait.min(Duration::from_millis(2))); g = self.clock.lock().unwrap(); continue }
            }
            g = self.tick.wait_timeout(g, wait).unwrap().0
        }
    }
}
const BIG: usize = 4 << 20;
/// Starts a light task.
pub fn start(make: Make, next: Next) -> Arc<Light> { let t = Arc::new(Light { state: AtomicU8::new(READY), body: UnsafeCell::new(Body { make: Some(make), next, run: None }) }); S.push(t.clone()); t }
/// Wakes `w` at this time. It may be woken earlier, and once more later.
pub fn alarm(w: &Waker, at: Instant) { let mut g = S.clock.lock().unwrap(); g.n += 1; let n = g.n; let first = g.list.peek().is_none_or(|a| at < a.at); g.list.push(Alarm { at, n, who: Arc::downgrade(&w.who) }); let on = g.on; S.start_clock(g); if on && first { S.tick.notify_one() } }

// ---- work that keeps a thread: files on slow disks, databases, other programs
type Work = Box<dyn FnOnce() + Send>;
#[derive(Default)] struct Pool { todo: VecDeque<Work>, idle: usize, n: usize }
static P: LazyLock<(Mutex<Pool>, Condvar)> = LazyLock::new(Default::default);
fn helpers() -> usize { static N: LazyLock<usize> = LazyLock::new(|| std::env::var("ZURVAN_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(64).max(1)); *N }
pub fn outside(w: Work) {
    let mut g = P.0.lock().unwrap(); g.todo.push_back(w); if g.idle > 0 { P.1.notify_one(); return } if g.n >= helpers() { return }
    g.n += 1; drop(g); if std::thread::Builder::new().stack_size(2 << 20).spawn(|| { let mut g = P.0.lock().unwrap(); loop { if let Some(w) = g.todo.pop_front() { drop(g); w(); g = P.0.lock().unwrap(); continue } g.idle += 1; let (h, t) = P.1.wait_timeout(g, Duration::from_secs(10)).unwrap(); g = h; g.idle -= 1; if t.timed_out() && g.todo.is_empty() { g.n -= 1; return } } }).is_err() {
        let mut g = P.0.lock().unwrap(); g.n -= 1; if g.n == 0 { while let Some(w) = g.todo.pop_front() { drop(g); w(); g = P.0.lock().unwrap() } } }
}
impl Ctx {
    /// Does something slow without keeping the place of other tasks.
    pub fn away<T: Send + 'static>(&mut self, work: impl FnOnce() -> T + Send + 'static, then: impl FnOnce(&mut Ctx, T) -> u64) -> u64 {
        if self.native == 0 { let r = work(); return then(self, r) } type Slot<T> = Arc<Mutex<Option<T>>>; let mut then = Some(then);
        self.waiting(|c| { let s: Slot<T> = Default::default(); let (k, w) = (s.clone(), c.waker()); outside(Box::new(move || { let r = work(); *k.lock().unwrap() = Some(r); w.wake() })); s }, |c, s| { let r = s.lock().unwrap().take()?; Some(then.take().unwrap()(c, r)) })
    }
}
