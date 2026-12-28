//! How a task waits. A built-in function never keeps a machine thread: when it cannot answer yet, it says who has to be
//! woken and returns; it is called again later and finds its own state in `Ctx::op`.
use crate::rt::Ctx;
use std::{any::Any, sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering::*}}};

/// Something that can be woken: a machine thread or a light task.
pub trait Sleeper: Send + Sync { fn wake(self: Arc<Self>); }
#[derive(Default)] pub struct Bell { on: Mutex<bool>, c: Condvar }
impl Sleeper for Bell { fn wake(self: Arc<Self>) { *self.on.lock().unwrap() = true; self.c.notify_one(); } }
impl Bell { pub fn sleep(&self) { let mut g = self.on.lock().unwrap(); while !*g { g = self.c.wait(g).unwrap() } *g = false } }
#[derive(Clone)] pub struct Waker { pub id: u64, pub who: Arc<dyn Sleeper> }
impl Waker { pub fn new(who: Arc<dyn Sleeper>) -> Waker { static N: AtomicU64 = AtomicU64::new(1); Waker { id: N.fetch_add(1, Relaxed), who } } pub fn wake(&self) { self.who.clone().wake() } }

/// The way to stop or interrupt a task from outside. The code of a program looks at `poke` in its loops and at `limit`
/// when it calls a function, so both ways are closed at once.
#[derive(Default)] pub struct Stop { on: AtomicBool, who: Mutex<Option<Who>> }
struct Who { poke: *const AtomicU8, limit: *const AtomicU64, waker: Waker }
unsafe impl Send for Who {}
impl Stop {
    pub fn on(&self) -> bool { self.on.load(SeqCst) }
    pub fn set(&self) { self.on.store(true, SeqCst); let g = self.who.lock().unwrap(); if let Some(w) = &*g { w.poke(); let k = w.waker.clone(); drop(g); k.wake() } }
    /// Asks the task to make room for another one.
    pub fn poke(&self) { if let Some(w) = &*self.who.lock().unwrap() { w.poke() } }
    pub fn join(&self, c: &Ctx, waker: Waker) { *self.who.lock().unwrap() = Some(Who { poke: &c.poke, limit: &c.limit, waker }); if self.on() { self.poke() } }
    pub fn leave(&self, c: &Ctx) { let mut g = self.who.lock().unwrap(); if g.as_ref().is_some_and(|w| std::ptr::eq(w.poke, &c.poke)) { *g = None } }
}
impl Who { fn poke(&self) { unsafe { (*self.poke).store(1, SeqCst); (*self.limit).store(u64::MAX, SeqCst) } } }

/// Why a task gave up its place.
pub const RUNS: u64 = 0; pub const WAITS: u64 = 1; pub const ROOM: u64 = 2; pub const DONE: u64 = 3;
impl Ctx {
    /// `start` makes the state of a wait, `look` says whether there is an answer already; it must have told the others whom to
    /// wake before it looks. When the state is dropped, the wait is over, also after `cancelled`.
    pub fn waiting<S: Any + Send>(&mut self, start: impl FnOnce(&mut Ctx) -> S, mut look: impl FnMut(&mut Ctx, &mut S) -> Option<u64>) -> u64 {
        let mut s = match self.op.take().and_then(|o| o.downcast::<S>().ok()) { Some(s) => s, None => { self.flush(); Box::new(start(self)) } };
        if let Some(v) = look(self, &mut s) { return v } if self.cancelled() { return 0 } self.op = Some(s); self.parked = WAITS; 0
    }
}
