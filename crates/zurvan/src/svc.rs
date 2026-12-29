//! Services that reach the outside world: AI, HTTP, the database and the web server.
use axum::extract::FromRequestParts;
use crate::{cgi, live, native::decode, rt::*, run::Loaded, wait::Stop};
use std::{collections::HashMap, io::Write, sync::{Arc, LazyLock, Mutex}, time::Duration};

pub static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_stack_size(WEB_STACK).max_blocking_threads(std::env::var("ZURVAN_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(64)).enable_all().build().expect("async runtime"));
#[allow(deprecated)] // `ring` keeps the build free of extra C tools; post-quantum keys can come later
pub static WEB: LazyLock<reqwest::Client> = LazyLock::new(|| client(reqwest::redirect::Policy::default()));
/// Does not follow the answer "it is over there".
static STAY: LazyLock<reqwest::Client> = LazyLock::new(|| client(reqwest::redirect::Policy::none()));
#[allow(deprecated)] fn client(p: reqwest::redirect::Policy) -> reqwest::Client { let _ = rustls::crypto::ring::default_provider().install_default(); let b = reqwest::Client::builder(); let b = match crate::net::proxy() { Ok(None) => b, Ok(Some((h, p))) => b.no_proxy().proxy(reqwest::Proxy::all(format!("socks5h://{h}:{p}")).expect("proxy")), Err(e) => { eprintln!("error: {e}"); std::process::exit(2) } }; b.timeout(Duration::from_secs(120)).connect_timeout(Duration::from_secs(15)).user_agent("zurvan").redirect(p).build().expect("http client") }
const WEB_STACK: usize = 8 << 20;
type Pairs = Vec<(String, String)>;
/// Waits for the network without keeping a thread, when the task is a light one.
pub fn soon<T: Send + 'static>(c: &mut Ctx, work: impl Future<Output = T> + Send + 'static, then: impl FnOnce(&mut Ctx, T) -> u64) -> u64 {
    if c.native == 0 { let r = RT.block_on(work); return then(c, r) } type Slot<T> = Arc<Mutex<Option<T>>>; let mut then = Some(then);
    c.waiting(|c| { let s: Slot<T> = Default::default(); let (k, w) = (s.clone(), c.waker()); let h = RT.spawn(async move { let r = work.await; *k.lock().unwrap() = Some(r); w.wake() }); (s, Ends(h.abort_handle())) }, |c, (s, _)| { let r = s.lock().unwrap().take()?; Some(then.take().unwrap()(c, r)) })
}
/// A request that nobody waits for any more is not finished.
struct Ends(tokio::task::AbortHandle); impl Drop for Ends { fn drop(&mut self) { self.0.abort() } }
async fn send(stay: bool, method: String, url: String, headers: Pairs, body: String) -> Result<(u16, Pairs, String), String> {
    let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| format!("unknown method {method}"))?;
    // the address without its query: queries may hold secrets
    let shown = url.split('?').next().unwrap_or("").to_string();
    let binary = headers.iter().any(|h| h.0 == "%bytes"); let body = if binary { crate::native::unb64(&body).ok_or("the body is not base64")? } else { body.into_bytes() }; let mut r = if stay { &STAY } else { &WEB }.request(m, url).body(body); for (k, v) in headers { if k.starts_with('%') { continue } r = r.header(k, v) } let r = r.send().await.map_err(|e| format!("{shown}: {}", if e.is_timeout() { "no answer in time" } else if e.is_connect() { "cannot connect" } else { "the request failed" }))?;
    let s = r.status().as_u16(); let mut h: Pairs = r.headers().iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).filter(|h| !h.0.starts_with('%')).collect(); let broke = |_| format!("{shown}: the answer broke off");
    // a text may be in an old alphabet, which its head names; everything else is bytes, and travels as base64 when it is no text
    if h.iter().any(|h| h.0 == "content-type" && h.1.starts_with("text/")) { return Ok((s, h, r.text().await.map_err(broke)?)) } let b = r.bytes().await.map_err(broke)?; let t = match String::from_utf8(b.to_vec()) { Ok(t) => t, Err(e) => { h.push(("%bytes".into(), "1".into())); crate::native::b64(e.as_bytes()) } }; Ok((s, h, t))
}
fn text_pairs(v: u64) -> Pairs { pairs(v).map(|(k, x)| (text(k).to_string(), text(x).to_string())).collect() }
fn str_map(c: &mut Ctx, p: impl IntoIterator<Item = (String, String)>) -> u64 { let m = c.h.map(true, true, 0); for (k, v) in p { let s = c.str(&v); if let Some(o) = c.h.map_put_with(m, Key::S(k.as_bytes()), s, |h| h.str(&k)) { c.release(o) } } m }
fn response(c: &mut Ctx, (s, h, b): (u16, Pairs, String)) -> u64 { let h = str_map(c, h); let b = c.str(&b); c.rec(0, 0b110, &[s as u64, h, b]) }

/// Lemura is the default AI. ZURVAN_RECORD=file keeps every call; ZURVAN_REPLAY=file answers from it without any cost.
async fn chat(req: String) -> Result<String, String> {
    static LOG: Mutex<()> = Mutex::new(());
    if let Ok(f) = std::env::var("ZURVAN_REPLAY") { let t = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?; return t.lines().filter_map(|l| serde_json::from_str::<(String, String)>(l).ok()).find(|x| x.0 == *req).map(|x| x.1).ok_or("this question is not in the recording".into()) }
    let key = std::env::var("LEMURA_API_KEY").map_err(|_| "set LEMURA_API_KEY to a key from https://lemura.ir/developers")?; let base = std::env::var("LEMURA_API_BASE").unwrap_or("https://lemura.ir/wp-json/lemuraai/v1".into());
    let (s, _, b) = send(false, "POST".into(), format!("{base}/chat/completions"), vec![("authorization".into(), format!("Bearer {key}")), ("content-type".into(), "application/json".into())], req.clone()).await?;
    if s >= 400 { let j: serde_json::Value = serde_json::from_str(&b).unwrap_or_default(); let m = j["error"]["message"].as_str().or(j["message"].as_str()).unwrap_or("no details"); return Err(format!("Lemura answered {s}: {m}")) }
    if let Ok(f) = std::env::var("ZURVAN_RECORD") { let _g = LOG.lock(); std::fs::OpenOptions::new().append(true).create(true).open(&f).and_then(|mut o| writeln!(o, "{}", serde_json::to_string(&(req, &b)).unwrap())).map_err(|e| format!("{f}: {e}"))? }
    Ok(b)
}

/// The same with `stream`: pieces as they come (server-sent events in the OpenAI format).
async fn live_chat(req: String, to: i64) -> Result<String, String> {
    use serde_json::{Value as J, json}; let post = live::Post::new(to); let give = |s: String| async { if s.is_empty() { true } else { post.put(s).await } };
    if std::env::var("ZURVAN_REPLAY").is_ok() { let b = chat(req).await?; let j: J = serde_json::from_str(&b).unwrap_or_default(); let t = j["choices"][0]["message"]["content"].as_str().unwrap_or("").to_string(); for w in t.split_inclusive(' ') { give(w.into()).await; } return Ok(b) }
    let key = std::env::var("LEMURA_API_KEY").map_err(|_| "set LEMURA_API_KEY to a key from https://lemura.ir/developers")?; let base = std::env::var("LEMURA_API_BASE").unwrap_or("https://lemura.ir/wp-json/lemuraai/v1".into());
    let mut j: J = serde_json::from_str(&req).map_err(|_| "the question is no JSON")?; j["stream"] = true.into(); j["stream_options"] = json!({"include_usage": true});
    let e = |e: reqwest::Error| if e.is_timeout() { "Lemura: no answer in time" } else { "Lemura: the answer broke off" }.to_string(); let mut r = WEB.post(format!("{base}/chat/completions")).timeout(Duration::from_secs(600)).header("authorization", format!("Bearer {key}")).header("content-type", "application/json").body(j.to_string()).send().await.map_err(e)?;
    if r.status().as_u16() >= 400 { let s = r.status().as_u16(); let j: J = serde_json::from_str(&r.text().await.unwrap_or_default()).unwrap_or_default(); return Err(format!("Lemura answered {s}: {}", j["error"]["message"].as_str().or(j["message"].as_str()).unwrap_or("no details"))) }
    // a service that knows no pieces answers in one
    if !r.headers().get("content-type").and_then(|h| h.to_str().ok()).unwrap_or("").contains("event-stream") { let b = r.text().await.map_err(e)?; let j: J = serde_json::from_str(&b).map_err(|_| "Lemura: this is no JSON")?; give(j["choices"][0]["message"]["content"].as_str().unwrap_or("").into()).await; return Ok(b) }
    let (mut held, mut all, mut calls, mut usage, mut done) = (vec![], String::new(), Vec::<J>::new(), J::Null, false);
    while !done { let Some(b) = r.chunk().await.map_err(e)? else { break }; held.extend_from_slice(&b); if held.len() > 8 << 20 { return Err("Lemura: a line without end".into()) }
        while let Some(i) = held.iter().position(|b| *b == b'\n') { let line = String::from_utf8_lossy(&held[..i]).trim().to_string(); held.drain(..=i); let Some(d) = line.strip_prefix("data:").map(str::trim) else { continue }; if d == "[DONE]" { done = true; break } let Ok(j) = serde_json::from_str::<J>(d) else { continue };
            if let Some(m) = j["error"]["message"].as_str() { return Err(format!("Lemura: {m}")) } if !j["usage"].is_null() { usage = j["usage"].clone() } let x = &j["choices"][0]["delta"];
            if let Some(t) = x["content"].as_str() { all += t; if !give(t.into()).await { return Err("nobody listens any more".into()) } }
            for c in x["tool_calls"].as_array().into_iter().flatten() { let i = c["index"].as_u64().unwrap_or(0) as usize; if i > 63 { continue } while calls.len() <= i { calls.push(json!({"id": "", "type": "function", "function": {"name": "", "arguments": ""}})) } let k = &mut calls[i]; if let Some(s) = c["id"].as_str() { k["id"] = s.into() } for f in ["name", "arguments"] { if let Some(s) = c["function"][f].as_str() { let o = k["function"][f].as_str().unwrap_or("").to_string() + s; k["function"][f] = o.into() } } } } }
    if !done && all.is_empty() && calls.is_empty() { return Err("Lemura: the answer broke off".into()) }
    let mut m = json!({"role": "assistant", "content": if all.is_empty() && !calls.is_empty() { J::Null } else { all.into() }}); if !calls.is_empty() { m["tool_calls"] = calls.into() } let mut o = json!({"choices": [{"message": m}]}); if !usage.is_null() { o["usage"] = usage } Ok(o.to_string())
}

enum Conn { Lite(rusqlite::Connection), /// the flag: inside a transaction; the time: when it was last used
    My(Box<mysql::Conn>, bool, std::time::Instant) }
/// Connections that nobody uses now, by address.
static REST: LazyLock<Mutex<HashMap<String, Vec<Conn>>>> = LazyLock::new(Default::default);
impl Conn { fn busy(&self) -> bool { match self { Conn::Lite(c) => !c.is_autocommit(), Conn::My(_, open, _) => *open } } }
/// A connection in the hand of a task. When the task ends in the middle of a transaction, the connection is closed, which undoes it.
struct Held { at: String, conn: Option<Conn>, pass: Option<Pass> }
impl Drop for Held { fn drop(&mut self) { if let Some(c) = self.conn.take().filter(|c| !c.busy()) { let mut g = REST.lock().unwrap(); let l = g.entry(std::mem::take(&mut self.at)).or_default(); if l.len() < 16 { l.push(c) } } } }
/// Who writes into which SQLite file, and who waits for that.
#[derive(Default)] struct Gate { taken: bool, line: std::collections::VecDeque<crate::wait::Waker> }
static GATES: LazyLock<Mutex<HashMap<String, Gate>>> = LazyLock::new(Default::default);
struct Pass(String);
impl Drop for Pass { fn drop(&mut self) { let w = GATES.lock().unwrap().get_mut(&self.0).and_then(|g| { g.taken = false; g.line.front().cloned() }); if let Some(w) = w { w.wake() } } }
struct Wish { at: String, id: u64, end: std::time::Instant }
impl Wish { fn go(&self, w: &crate::wait::Waker) -> Option<Pass> { let mut m = GATES.lock().unwrap(); let g = m.entry(self.at.clone()).or_default(); if !g.taken && g.line.front().is_none_or(|x| x.id == w.id) { g.line.pop_front(); g.taken = true; return Some(Pass(self.at.clone())) } if !g.line.iter().any(|x| x.id == w.id) { g.line.push_back(w.clone()) } None } }
/// Whoever gives up leaves the line, and the next one hears about it.
impl Drop for Wish { fn drop(&mut self) { let w = GATES.lock().unwrap().get_mut(&self.at).and_then(|g| { let n = g.line.len(); g.line.retain(|x| x.id != self.id); if n != g.line.len() && !g.taken { g.line.front().cloned() } else { None } }); if let Some(w) = w { w.wake() } } }
type Slot = Arc<Mutex<Option<(Box<Held>, Result<(String, u64, u64), String>)>>>;
/// How a writer waits; by this a question that goes on is told from one that has its turn already.
type InLine = (Wish, Option<Box<Held>>, Option<Slot>);
fn ask(c: &mut Ctx, a: &[u64], then: impl FnOnce(&mut Ctx, Result<(String, u64, u64), String>) -> u64) -> u64 {
    let at = db_name(); let sql = text(a[0]).to_string(); let args = db_args(a[1]); let have = if c.op.is_none() { c.db.take().and_then(|h| h.downcast::<Held>().ok()).filter(|h| h.at == at) } else { None };
    // SQLite takes one writer at a time. Those of this program stand in line instead of being refused after a while; whoever
    // has a transaction open keeps the turn until it ends.
    let word = sql.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_uppercase();
    if !at.starts_with("mysql://") && c.op.as_ref().map_or_else(|| have.as_ref().is_none_or(|h| h.pass.is_none()), |o| o.is::<InLine>()) && !["SELECT", "PRAGMA", "EXPLAIN", "WITH", "VALUES"].contains(&word.as_str()) {
        let mut then = Some(then); let mut job = Some((sql, args));
        return c.waiting(|c| { let end = std::time::Instant::now() + Duration::from_secs(30); let w = c.waker(); if c.native != 0 { crate::sched::alarm(&w, end); } (Wish { at: at.clone(), id: w.id, end }, have, None::<Slot>) }, |c, (wish, have, slot)| {
            if slot.is_none() { let w = c.waker(); let Some(pass) = wish.go(&w) else { if std::time::Instant::now() < wish.end { return None } return Some(then.take().unwrap()(c, Err("the database is busy: somebody holds a transaction open for more than 30 seconds".into()))) }; let (sql, args) = job.take()?; let mut h = have.take().unwrap_or_else(|| { let conn = REST.lock().unwrap().get_mut(&at).and_then(|l| l.pop()); Box::new(Held { at: at.clone(), conn, pass: None }) }); h.pass = Some(pass);
                let s: Slot = Default::default(); let k = s.clone(); crate::sched::outside(Box::new(move || { let r = db(&mut h, &sql, args); if !h.conn.as_ref().is_some_and(|c| c.busy()) { h.pass = None } *k.lock().unwrap() = Some((h, r)); w.wake() })); *slot = Some(s) }
            let (h, r) = slot.as_ref()?.lock().unwrap().take()?; if c.native == 0 || h.conn.as_ref().is_some_and(|c| c.busy()) { c.db = Some(h) } Some(then.take().unwrap()(c, r))
        })
    }
    // a light task gives the connection back after every question, unless a transaction is open
    c.away(move || { let mut h = have.unwrap_or_else(|| { let conn = REST.lock().unwrap().get_mut(&at).and_then(|l| l.pop()); Box::new(Held { at, conn, pass: None }) }); let r = db(&mut h, &sql, args); if !h.conn.as_ref().is_some_and(|c| c.busy()) { h.pass = None } (h, r) }, |c, (h, r)| { if c.native == 0 || h.conn.as_ref().is_some_and(|c| c.busy()) { c.db = Some(h) } then(c, r) })
}
/// Databases in memory, only for tests.
static MADE_UP: Mutex<Vec<Option<Held>>> = Mutex::new(vec![]);
fn made_up(a: &[u64]) -> Result<(String, u64, u64), String> { let mut g = MADE_UP.lock().unwrap(); let h = g.get_mut(a[0] as usize).and_then(|h| h.as_mut()).ok_or("this is no test database")?; db(h, text(a[1]), db_args(a[2])) }
fn db_name() -> String { std::env::var("ZURVAN_DB").unwrap_or("app.db".into()) }
/// New tables also get InnoDB: with the old MyISAM a transaction that fails would silently keep half of its work.
/// Many hosts still create databases with an old alphabet that turns Persian into `???`.
/// An empty database is switched to utf8mb4; one with tables is left alone, with a warning.
fn unicode(c: &mut mysql::Conn) -> Result<(), mysql::Error> {
    use mysql::prelude::Queryable; let set: Option<String> = c.query_first("SELECT @@character_set_database")?; if set.is_none_or(|s| s == "utf8mb4") { return Ok(()) }
    let n: Option<u64> = c.query_first("SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = DATABASE()")?;
    if n == Some(0) && c.query_drop("ALTER DATABASE CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci").is_ok() { return Ok(()) }
    static ONCE: std::sync::Once = std::sync::Once::new(); ONCE.call_once(|| eprintln!("warning: new tables of this database are not utf8mb4; write `DEFAULT CHARSET utf8mb4` after CREATE TABLE, or Persian text is lost")); Ok(())
}
fn open(at: &str) -> Result<Conn, String> {
    // the address holds the password, so it never appears in a message
    if at.starts_with("mysql://") { let o = mysql::OptsBuilder::from_opts(mysql::Opts::from_url(at).map_err(|_| "ZURVAN_DB is not a valid mysql:// address")?).tcp_connect_timeout(Some(Duration::from_secs(10))).init(vec!["SET NAMES utf8mb4", "SET SESSION default_storage_engine = InnoDB"]); return mysql::Conn::new(o).and_then(|mut c| { unicode(&mut c)?; Ok(Conn::My(Box::new(c), false, std::time::Instant::now())) }).map_err(|e| format!("database: {}", match e { mysql::Error::MySqlError(e) => e.message, _ => "cannot connect".into() })) }
    let c = rusqlite::Connection::open(at).map_err(|e| format!("{at}: {e}"))?; c.busy_timeout(Duration::from_secs(30)).map_err(|e| e.to_string())?; let _ = c.pragma_update(None, "journal_mode", "WAL"); let _ = c.pragma_update(None, "foreign_keys", true); Ok(Conn::Lite(c))
}
#[derive(Clone)] enum A { Null, Int(i64), Num(f64), Text(String) }
fn db_args(v: u64) -> Vec<A> { items(v).iter().map(|x| match tag(*x) { 0 => A::Null, 2 => A::Num(f64::from_bits(fields(*x)[0])), 3 => A::Text(text(fields(*x)[0]).into()), _ => A::Int(fields(*x)[0] as i64) }).collect() }
const LOST: &str = "the connection to the database was lost";
/// Rows as JSON, changed rows, last new id.
fn db(h: &mut Held, sql: &str, args: Vec<A>) -> Result<(String, u64, u64), String> {
    // database servers hang up on whoever was silent for a while, shared hosts after a few seconds: such a connection is asked first
    if let Some(Conn::My(c, false, last)) = &mut h.conn { if last.elapsed() > Duration::from_secs(1) && c.ping().is_err() { h.conn = None } }
    let open = h.conn.as_ref().is_some_and(|c| c.busy()); let looks = !open && h.at.starts_with("mysql://") && sql.trim_start().get(..6).is_some_and(|w| w.eq_ignore_ascii_case("select"));
    // lost all the same: only a question that changes nothing may be sent twice
    match db_once(h, sql, args.clone()) { Err(m) if m == LOST && looks => db_once(h, sql, args), r => r }
}
fn db_once(h: &mut Held, sql: &str, args: Vec<A>) -> Result<(String, u64, u64), String> {
    use serde_json::Value as J; if h.conn.is_none() { h.conn = Some(open(&h.at)?) }
        let r = match h.conn.as_mut().unwrap() {
            Conn::Lite(c) => {
                use rusqlite::types::{Value as V, ValueRef as R}; let args = args.into_iter().map(|a| match a { A::Null => V::Null, A::Int(i) => V::Integer(i), A::Num(n) => V::Real(n), A::Text(t) => V::Text(t) }); let mut out = vec![];
                { let mut q = c.prepare_cached(sql).map_err(|e| e.to_string())?; let names: Vec<String> = q.column_names().into_iter().map(|s| s.to_string()).collect(); let mut rows = q.query(rusqlite::params_from_iter(args)).map_err(|e| e.to_string())?;
                while let Some(r) = rows.next().map_err(|e| e.to_string())? { let mut o = serde_json::Map::new(); for (i, n) in names.iter().enumerate() { o.insert(n.clone(), match r.get_ref(i).map_err(|e| e.to_string())? { R::Null => J::Null, R::Integer(x) => x.into(), R::Real(x) => x.into(), R::Text(t) => String::from_utf8_lossy(t).into(), R::Blob(b) => crate::native::b64(b).into() }); } out.push(J::Object(o)) } }
                (J::Array(out).to_string(), c.changes(), c.last_insert_rowid() as u64)
            }
            Conn::My(c, open, last) => {
                *last = std::time::Instant::now();
                use mysql::{Value as V, prelude::Queryable}; let args: Vec<V> = args.into_iter().map(|a| match a { A::Null => V::NULL, A::Int(i) => V::Int(i), A::Num(n) => V::Double(n), A::Text(t) => V::Bytes(t.into_bytes()) }).collect(); let word = sql.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_uppercase(); let mut out = vec![];
                fn row(r: mysql::Row, out: &mut Vec<J>) { let cs = r.columns(); let mut o = serde_json::Map::new(); for (k, v) in cs.iter().zip(r.unwrap()) { let bin = k.character_set() == 63 && k.column_type().is_character_type(); o.insert(k.name_str().into_owned(), match v { V::NULL => J::Null, V::Int(x) => x.into(), V::UInt(x) => x.into(), V::Float(x) => (x as f64).into(), V::Double(x) => x.into(), V::Bytes(b) => if bin { crate::native::b64(&b).into() } else { String::from_utf8_lossy(&b).into() }, V::Date(y, m, d, h, i, s, _) => format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02}:{s:02}").into(), V::Time(n, d, h, i, s, _) => format!("{}{:02}:{i:02}:{s:02}", if n { "-" } else { "" }, d * 24 + h as u32).into() }); } out.push(J::Object(o)) }
                let e = |e: mysql::Error| match e { mysql::Error::MySqlError(e) => if e.code == 1213 || e.code == 1205 { format!("%again{}", e.message) } else if [1053, 1927, 4031].contains(&e.code) { "%lost".into() } else { e.message }, mysql::Error::IoError(_) | mysql::Error::CodecError(_) => "%lost".into(), e => e.to_string() };
                // transaction words cannot be prepared
                if ["BEGIN", "COMMIT", "ROLLBACK", "START"].contains(&word.as_str()) && args.is_empty() { let r = c.query_drop(sql).map_err(e); *open = word == "BEGIN" || word == "START"; if r.is_err() { h.conn = None; } r.map_err(|m| if m == "%lost" { LOST.into() } else { m })?; return Ok(("[]".into(), 0, 0)) }
                // two writers blocked each other: the server undid this statement and asks to repeat it.
                // Inside a transaction everything before it is undone too, so there the program has to decide.
                let mut tries = 0; let r = loop {
                    out.clear(); let r = c.exec_iter(sql, args.clone()).map_err(e).and_then(|mut q| { let n = (q.affected_rows(), q.last_insert_id().unwrap_or(0)); for r in q.by_ref() { row(r.map_err(e)?, &mut out) } Ok(n) });
                    match r { Err(m) if m.starts_with("%again") => { if *open || tries == 8 { *open = false; break Err(m[6..].to_string()) } tries += 1; std::thread::sleep(Duration::from_millis(5 << tries.min(6))) } r => break r }
                };
                match r { Ok((n, i)) => (J::Array(out).to_string(), n, i), Err(m) => { if m == "%lost" { h.conn = None; return Err(LOST.into()) } return Err(m) } }
            }
        }; Ok(r)
}

/// The CGI request that `main` already read while looking for a copy in memory.
pub static PENDING: Mutex<Option<cgi::Cgi>> = Mutex::new(None);
struct Req { method: String, path: String, query: String, headers: Pairs, body: String }
/// A body that is no text travels as base64, with the header `%bytes`, which nobody can send from outside.
fn body(b: Vec<u8>, h: &mut Pairs) -> String { h.retain(|h| !h.0.starts_with('%')); String::from_utf8(b).unwrap_or_else(|e| { h.push(("%bytes".into(), "1".into())); crate::native::b64(e.as_bytes()) }) }
/// One request on its own memory: a mistake in it ends only this request.
fn request(c: &mut Ctx, r: Req) -> (String, u64) {
    // whoever only asks for the head gets the head of the page; the web server leaves the rest out
    let r = if r.method == "HEAD" { Req { method: "GET".into(), ..r } } else { r };
    let q: Pairs = r.query.split('&').filter(|x| !x.is_empty()).map(|p| { let (k, v) = p.split_once('=').unwrap_or((p, "")); (decode(k, true), decode(v, true)) }).collect();
    let line = format!("{} {}", r.method, r.path); let (m, p) = (c.str(&r.method), c.str(&r.path)); let q = str_map(c, q); let h = str_map(c, r.headers); let b = c.str(&r.body); (line, c.rec(0, 0b11111, &[m, p, q, h, b]))
}
type Reply = (u16, Pairs, Vec<u8>);
/// Tools that look what a site is made with find it by this. The version stays out, it would only help attackers. A program
/// that sets the header itself has the last word; an empty one takes it away.
fn made_with(h: &mut Pairs) { const N: &str = "x-powered-by"; if !h.iter().any(|x| x.0.eq_ignore_ascii_case(N)) { h.push((N.into(), "Zurvan".into())) } else { h.retain(|x| !x.0.eq_ignore_ascii_case(N) || !x.1.trim().is_empty()) } }
/// An answer that goes on after the function has returned; true: a WebSocket.
fn goes_on(h: &mut Pairs) -> Option<(bool, live::Hold)> { let i = h.iter().position(|h| h.0 == "%live" || h.0 == "%socket")?; let (k, v) = h.remove(i); Some((k == "%socket", live::hold(&v)?)) }
fn events(h: &Pairs) -> bool { h.iter().any(|h| h.0 == "content-type" && h.1.starts_with("text/event-stream")) }
fn reply(c: &mut Ctx, line: &str, o: u64) -> Reply {
    c.flush(); if c.trap != 0 { cgi::log(&format!("{line}: stopped at {}: {}", c.place(), c.msg)); return (500, vec![("content-type".into(), "application/json".into())], "{\"error\":\"internal error\"}".into()) }
    let v = fields(o); let s = v[0] as i64; let mut h = text_pairs(v[1]); let n = h.len(); h.retain(|h| h.0 != "%bytes"); let packed = h.len() < n; made_with(&mut h); let b = if packed { crate::native::unb64(text(v[2])).unwrap_or_default() } else { text(v[2]).into() }; (if (100..1000).contains(&s) { s as u16 } else { 500 }, h, b)
}
fn answer(l: &Loaded, f: u32, r: Req) -> Reply { let mut c = l.ctx(); c.stack(if cgi::is_cgi() { 1 << 20 } else { WEB_STACK - (64 << 10) }); let (line, q) = request(&mut c, r); let o = (c.call)(&mut c, f, &[0, q]); reply(&mut c, &line, o) }
/// The same as a light task: thousands of visitors may wait at the same time.
async fn answered(l: &'static Loaded, f: u32, r: Req) -> Option<Reply> {
    if l.code.is_none() { return tokio::task::spawn_blocking(move || answer(l, f, r)).await.ok() }
    let (tx, rx) = tokio::sync::oneshot::channel(); let (mut tx, mut r, mut line) = (Some(tx), Some(r), String::new()); let stop = Arc::new(Stop::default()); let _gone = Gone(stop.clone());
    crate::task::launch(l, false, Default::default(), stop, Box::new(move |c, o| match o { None => { let (n, q) = request(c, r.take()?); line = n; Some((f, vec![0, q])) } Some(o) => { let a = reply(c, &line, o); let _ = tx.take()?.send(a); None } })); rx.await.ok()
}
/// A visitor who went away needs no answer.
struct Gone(Arc<Stop>); impl Drop for Gone { fn drop(&mut self) { self.0.set() } }
fn serve(l: &'static Loaded, f: u32, port: i64) -> Result<(), String> {
    let max = 16 << 20;
    if cgi::is_cgi() {
        let mut r = PENDING.lock().unwrap().take().map_or_else(cgi::read, Ok)?; let body = body(r.body, &mut r.headers);
        let short = r.method == "HEAD"; let (s, mut h, b) = answer(l, f, Req { method: r.method, path: r.path, query: r.query, headers: r.headers, body }); let on = goes_on(&mut h); cgi::write(s, &h, if short { &[] } else { &b }); if let Some((_, on)) = on { live::print(on, events(&h)) } return Ok(());
    }
    let port = u16::try_from(port).map_err(|_| format!("{port} is not a port"))?; let host = std::env::var("ZURVAN_HOST").unwrap_or("127.0.0.1".into());
    RT.block_on(async move {
        let app = axum::Router::new().fallback(move |r: axum::extract::Request| async move {
            let (mut p, b) = r.into_parts(); let up = if p.headers.contains_key("upgrade") { axum::extract::ws::WebSocketUpgrade::from_request_parts(&mut p, &()).await.ok() } else { None }; let plain = |s: u16, m: &str| axum::http::Response::builder().status(s).body(axum::body::Body::from(m.to_string())).unwrap();
            let Ok(b) = axum::body::to_bytes(b, max).await else { return plain(413, "too large") }; let mut headers: Pairs = p.headers.iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect(); let body = body(b.to_vec(), &mut headers);
            let q = Req { method: p.method.to_string(), path: decode(p.uri.path(), false), query: p.uri.query().unwrap_or("").into(), headers, body };
            let Some((s, mut h, b)) = answered(l, f, q).await else { return plain(500, "internal error") };
            let on = goes_on(&mut h); if let Some((true, on)) = on { return match up { Some(u) => u.max_message_size(live::MESSAGE).on_upgrade(move |w| live::talk(w, on)), None => plain(426, "this address speaks WebSocket") } }
            let sse = events(&h); let mut o = axum::http::Response::builder().status(s); for (k, v) in h { if let (Ok(k), Ok(v)) = (axum::http::HeaderName::try_from(k), axum::http::HeaderValue::from_str(&v)) { o = o.header(k, v) } } o.body(match on { Some((_, on)) => live::body(on, sse), None => axum::body::Body::from(b) }).unwrap_or_else(|_| plain(500, "internal error"))
        });
        #[cfg(unix)] if let Some(p) = std::env::var_os("ZURVAN_SOCKET") {
            // stays while there is work, ends after a quiet time or when a new version was uploaded
            use std::sync::atomic::{AtomicU64, Ordering::Relaxed}; static LAST: AtomicU64 = AtomicU64::new(0); let t0 = std::time::Instant::now(); let p = std::path::PathBuf::from(p); let tmp = p.with_extension(std::process::id().to_string()); let _ = std::fs::remove_file(&tmp); let l = tokio::net::UnixListener::bind(&tmp).map_err(|e| e.to_string())?; std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
            let quiet = std::env::var("ZURVAN_QUIET").ok().and_then(|v| v.parse().ok()).unwrap_or(600u64); let app = app.layer(axum::middleware::map_request(move |r: axum::extract::Request| async move { LAST.store(t0.elapsed().as_secs(), Relaxed); r })); let q = p.clone();
            let end = async move { loop { tokio::time::sleep(Duration::from_secs(5)).await; if t0.elapsed().as_secs() - LAST.load(Relaxed) > quiet || cgi::socket().is_none_or(|x| x != q) { return } } }; axum::serve(l, app).with_graceful_shutdown(end).await.map_err(|e| e.to_string())?; let _ = std::fs::remove_file(&p); return Ok(());
        }
        // a socket in the file system instead of a port: only who may open the file gets in (user and group of the program)
        #[cfg(unix)] if let Ok(p) = std::env::var("ZURVAN_LISTEN") {
            use std::os::unix::fs::{FileTypeExt, PermissionsExt}; let p = std::path::PathBuf::from(p.strip_prefix("unix:").ok_or("ZURVAN_LISTEN: expected unix:/run/name/name.sock")?); let e = |e: std::io::Error| format!("{}: {e}", p.display());
            if std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_socket()) { std::fs::remove_file(&p).map_err(e)? } let l = tokio::net::UnixListener::bind(&p).map_err(e)?; std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o660)).map_err(e)?; eprintln!("listening on {}", p.display()); return axum::serve(l, app).await.map_err(|e| e.to_string());
        }
        let l = tokio::net::TcpListener::bind((host.as_str(), port)).await.map_err(|e| format!("port {port}: {e}"))?; eprintln!("listening on http://{}", l.local_addr().map_err(|e| e.to_string())?); axum::serve(l, app).await.map_err(|e| e.to_string())
    })
}

pub const TABLE: &[(&str, F)] = &[
    // the address is read by the same reader that uses it, and a limited package is not led on to another host
    ("Http.send", |c, a| { if c.op.is_none() && !c.limits.is_empty() { let host = reqwest::Url::parse(text(a[1])).ok().and_then(|u| u.host_str().map(String::from)).unwrap_or_default(); if let Err(e) = c.host_ok("Http", &host) { return c.bad(e) } } let w = send(!c.limits.is_empty(), text(a[0]).into(), text(a[1]).into(), text_pairs(a[2]), text(a[3]).into()); soon(c, w, |c, r| c.res(r, |c, r| (response(c, r), true))) }),
    // every piece goes into a channel at once; the whole answer, as if it had come in one, is the result
    ("Ai.live", |c, a| { let (req, id) = (text(a[0]).to_string(), fields(a[1])[0] as i64); soon(c, live_chat(req, id), |c, r| c.res(r, |c, s| (c.str(&s), true))) }),
    ("Ai.chat", |c, a| { let w = chat(text(a[0]).into()); soon(c, w, |c, r| c.res(r, |c, s| (c.str(&s), true))) }),
    ("test_db_", |_, _| { let mut g = MADE_UP.lock().unwrap(); g.push(rusqlite::Connection::open_in_memory().ok().map(|c| Held { at: String::new(), conn: Some(Conn::Lite(c)), pass: None })); g.len() as u64 - 1 }),
    ("test_run_", |c, a| { let r = made_up(a); c.res(r, |c, s| (c.str(&s.0), true)) }),
    ("test_change_", |c, a| { let r = made_up(a); c.res(r, |c, s| (c.rec(0, 0, &[s.1, s.2]), true)) }),
    ("Db.run", |c, a| ask(c, a, |c, r| c.res(r, |c, s| (c.str(&s.0), true)))),
    ("Db.change", |c, a| ask(c, a, |c, r| c.res(r, |c, s| (c.rec(0, 0, &[s.1, s.2]), true)))),
    ("Db.kind", |c, _| c.str(if db_name().starts_with("mysql://") { "mysql" } else { "sqlite" })),
    ("serve", |c, a| { c.flush(); if !fields(a[1]).is_empty() || !c.prov_stack.is_empty() { return c.bad("serve: the handler must be a plain function, outside of `provide`; every request runs on its own memory".into()) } let l: &'static Loaded = unsafe { &*(c.engine as *const Loaded) }; let (f, p) = (tag(a[1]) as u32, a[0] as i64); c.away(move || serve(l, f, p), |c, r| c.res(r, |_, _| (0, false))) }),
];
