//! Answers that go on: events and WebSockets. Both are ordinary channels for the program, so it can wait for a message of
//! the visitor and for anything else at the same time; here is the side of the web server.
use crate::{cgi, rt::*, svc::RT, task::{self, Door}, wait::*};
use axum::{body::Body, extract::ws::{Message, WebSocket}};
use futures_util::{SinkExt, StreamExt, stream};
use std::{collections::HashMap, sync::{Arc, LazyLock, Mutex}, time::Duration};
use tokio::{sync::Notify, time::{sleep, timeout}};
use zurvan_core::parcel::P;

/// How long a program may go on after its visitor left, and how long an answer may lie before the server takes it.
const AFTER: Duration = Duration::from_secs(10); const LIES: Duration = Duration::from_secs(60);
/// Proxies cut lines that are silent for longer.
const QUIET: Duration = Duration::from_secs(15);
/// The largest message of a visitor.
pub const MESSAGE: usize = 1 << 20;

/// The tasks behind answers that go on, by the channel they write to.
struct Feed { stop: Arc<Stop>, doors: Vec<i64>, taken: bool, /** the work ended before the server came for it: what it wrote still waits in the channel */ over: bool }
static FEEDS: LazyLock<Mutex<HashMap<i64, Feed>>> = LazyLock::new(Default::default);
/// The server's hold on such a task. When it is dropped the channels close, and the task has a moment to say goodbye.
pub struct Hold { id: i64, stop: Arc<Stop>, doors: Vec<i64> }
pub fn hold(id: &str) -> Option<Hold> { let id = id.parse().ok()?; let mut g = FEEDS.lock().unwrap(); let f = g.get_mut(&id).filter(|f| !f.taken)?; f.taken = true; let h = Hold { id, stop: f.stop.clone(), doors: f.doors.clone() }; if f.over { g.remove(&id); } Some(h) }
impl Drop for Hold {
    fn drop(&mut self) {
        for d in &self.doors { task::shut(*d, true) } let (id, stop) = (self.id, self.stop.clone());
        if FEEDS.lock().unwrap().contains_key(&id) { RT.spawn(async move { sleep(AFTER).await; if FEEDS.lock().unwrap().contains_key(&id) { stop.set() } }); }
    }
}

/// Waits at a channel without a thread and without a task of the program.
struct Ear(Notify); impl Sleeper for Ear { fn wake(self: Arc<Self>) { self.0.notify_one() } }
pub struct Post { door: Option<Door>, ear: Arc<Ear>, w: Waker }
impl Post {
    pub fn new(id: i64) -> Post { let ear = Arc::new(Ear(Notify::new())); Post { door: task::door(id), w: Waker::new(ear.clone()), ear } }
    async fn next(&self) -> Option<String> { let d = self.door.as_ref()?; loop { match d.lock().unwrap().take(&self.w) { Ok(p) => return p.map(|p| match p { P::Str(_, b) => String::from_utf8_lossy(&b).into_owned(), _ => String::new() }), Err(()) => {} } self.ear.0.notified().await } }
    pub async fn put(&self, s: String) -> bool { let Some(d) = &self.door else { return false }; let mut p = Some(P::Str(s.is_ascii() as u8, s.into_bytes())); loop { if let Some(r) = d.lock().unwrap().give(&mut p, &self.w) { return r } self.ear.0.notified().await } }
}
impl Drop for Post { fn drop(&mut self) { if let Some(d) = &self.door { d.lock().unwrap().leave(self.w.id) } } }

/// The body of an answer that is sent piece by piece.
pub fn body(h: Hold, events: bool) -> Body {
    let p = Post::new(h.id);
    Body::from_stream(stream::unfold((h, p), move |(h, p)| async move {
        let s = if events { timeout(QUIET, p.next()).await.unwrap_or_else(|_| Some(":\n\n".into())) } else { p.next().await }?; Some((Ok::<_, std::convert::Infallible>(s), (h, p)))
    }))
}
/// On hosts without a server of our own, the answer goes to the output as it comes.
pub fn print(h: Hold, events: bool) {
    let p = Post::new(h.id); RT.block_on(async { while let Some(s) = if events { timeout(QUIET, p.next()).await.unwrap_or_else(|_| Some(":\n\n".into())) } else { p.next().await } { if !cgi::more(s.as_bytes()) { break } } }); drop(p); drop(h)
}
/// One conversation. `h.doors`: what the program writes, and what the visitor sends.
pub async fn talk(ws: WebSocket, h: Hold) {
    let (mut to, mut from) = ws.split(); let (out, inbox) = (Post::new(h.doors[0]), Post::new(h.doors[1]));
    let hears = async { while let Ok(Some(Ok(m))) = timeout(QUIET * 4, from.next()).await { match m { Message::Text(t) => if !inbox.put(t.to_string()).await { std::future::pending::<()>().await }, Message::Binary(_) | Message::Close(_) => return, _ => {} } } };
    let says = async { loop { let m = match timeout(QUIET, out.next()).await { Ok(Some(s)) => Message::Text(s.into()), Ok(None) => { let _ = to.send(Message::Close(None)).await; return } Err(_) => Message::Ping(Default::default()) }; if to.send(m).await.is_err() { return } } };
    tokio::select! { _ = hears => {} _ = says => {} }
}

struct Topic { doors: Vec<Door> }
static TOPICS: LazyLock<Mutex<HashMap<String, Topic>>> = LazyLock::new(Default::default);
fn id(v: u64) -> i64 { fields(v)[0] as i64 }
pub const TABLE: &[(&str, F)] = &[
    // the work, and the channels that end with it; the first one is the answer
    ("live_", |c, a| {
        let doors: Vec<i64> = items(a[1]).iter().map(|x| id(*x)).collect(); let (key, stop, p) = (doors[0], Arc::new(Stop::default()), c.pack(a[0])); FEEDS.lock().unwrap().insert(key, Feed { stop: stop.clone(), doors: doors.clone(), taken: false, over: false }); let s = stop.clone();
        let ok = task::launch(task::loaded(c), c.capture.is_some(), task::provided(c), stop, Box::new(move |c, r| match r { None => { let f = c.h.unpack(&p); Some((tag(f) as u32, vec![f])) } Some(_) => { if c.trap != 0 && !c.cancelled() { cgi::log(&format!("a live answer stopped at {}: {}", c.place(), c.msg)) } { let mut g = FEEDS.lock().unwrap(); if let Some(f) = g.get_mut(&key) { if f.taken { g.remove(&key); } else { f.over = true } } } for d in &doors { task::shut(*d, false) } None } }));
        if !ok { FEEDS.lock().unwrap().remove(&key); return c.fail("this system does not allow another thread") }
        RT.spawn(async move { sleep(LIES).await; let left = { let mut g = FEEDS.lock().unwrap(); match g.get(&key) { Some(f) if !f.taken => if f.over { g.remove(&key) } else { s.set(); None }, _ => None } }; if let Some(f) = left { for d in f.doors { task::shut(d, true) } } }); 0
    }),
    ("Topic.join", |c, a| { let (i, d) = task::open(64); let mut g = TOPICS.lock().unwrap(); g.entry(text(a[0]).into()).or_insert(Topic { doors: vec![] }).doors.push(d); c.rec(0, 0, &[i as u64]) }),
    // whoever is 64 messages behind has left without saying so
    ("Topic.send", |c, a| { let mut g = TOPICS.lock().unwrap(); let Some(t) = g.get_mut(text(a[0])) else { return 0 }; t.doors.retain(|d| { let mut g = d.lock().unwrap(); let p = c.pack(a[1]); g.post(p) }); let n = t.doors.len(); if n == 0 { g.remove(text(a[0])); } n as u64 }),
];
