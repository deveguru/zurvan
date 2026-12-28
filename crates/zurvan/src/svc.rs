//! Services that reach the outside world: AI, HTTP, the database and the web server.
use crate::{cgi, rt::*, run::Loaded};
use std::{cell::RefCell, collections::HashMap, io::Write, sync::{LazyLock, Mutex}, time::Duration};

pub static RT: LazyLock<tokio::runtime::Runtime> = LazyLock::new(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).thread_stack_size(WEB_STACK).max_blocking_threads(std::env::var("ZURVAN_THREADS").ok().and_then(|v| v.parse().ok()).unwrap_or(64)).enable_all().build().expect("async runtime"));
#[allow(deprecated)] // `ring` keeps the build free of extra C tools; post-quantum keys can come later
pub static WEB: LazyLock<reqwest::Client> = LazyLock::new(|| { let _ = rustls::crypto::ring::default_provider().install_default(); reqwest::Client::builder().timeout(Duration::from_secs(120)).connect_timeout(Duration::from_secs(15)).user_agent("zurvan").build().expect("http client") });
const WEB_STACK: usize = 8 << 20;
type Pairs = Vec<(String, String)>;
fn send(method: &str, url: &str, headers: Pairs, body: String) -> Result<(u16, Pairs, String), String> {
    let m = reqwest::Method::from_bytes(method.as_bytes()).map_err(|_| format!("unknown method {method}"))?;
    // the address without its query: queries may hold secrets
    let shown = url.split('?').next().unwrap_or("").to_string();
    RT.block_on(async { let mut r = WEB.request(m, url).body(body); for (k, v) in headers { r = r.header(k, v) } let r = r.send().await.map_err(|e| format!("{shown}: {}", if e.is_timeout() { "no answer in time" } else if e.is_connect() { "cannot connect" } else { "the request failed" }))?;
        let s = r.status().as_u16(); let h = r.headers().iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect(); Ok((s, h, r.text().await.map_err(|_| format!("{shown}: the answer broke off"))?)) })
}
fn text_pairs(v: u64) -> Pairs { pairs(v).map(|(k, x)| (text(k).to_string(), text(x).to_string())).collect() }
fn str_map(c: &mut Ctx, p: impl IntoIterator<Item = (String, String)>) -> u64 { let m = c.h.map(true, true, 0); for (k, v) in p { let s = c.str(&v); if let Some(o) = c.h.map_put_with(m, Key::S(k.as_bytes()), s, |h| h.str(&k)) { c.release(o) } } m }
fn response(c: &mut Ctx, (s, h, b): (u16, Pairs, String)) -> u64 { let h = str_map(c, h); let b = c.str(&b); c.rec(0, 0b110, &[s as u64, h, b]) }

/// Lemura is the default AI. ZURVAN_RECORD=file keeps every call; ZURVAN_REPLAY=file answers from it without any cost.
fn chat(req: &str) -> Result<String, String> {
    static LOG: Mutex<()> = Mutex::new(());
    if let Ok(f) = std::env::var("ZURVAN_REPLAY") { let t = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?; return t.lines().filter_map(|l| serde_json::from_str::<(String, String)>(l).ok()).find(|x| x.0 == req).map(|x| x.1).ok_or("this question is not in the recording".into()) }
    let key = std::env::var("LEMURA_API_KEY").map_err(|_| "set LEMURA_API_KEY to a key from https://lemura.ir/developers")?; let base = std::env::var("LEMURA_API_BASE").unwrap_or("https://lemura.ir/wp-json/lemuraai/v1".into());
    let (s, _, b) = send("POST", &format!("{base}/chat/completions"), vec![("authorization".into(), format!("Bearer {key}")), ("content-type".into(), "application/json".into())], req.into())?;
    if s >= 400 { let j: serde_json::Value = serde_json::from_str(&b).unwrap_or_default(); let m = j["error"]["message"].as_str().or(j["message"].as_str()).unwrap_or("no details"); return Err(format!("Lemura answered {s}: {m}")) }
    if let Ok(f) = std::env::var("ZURVAN_RECORD") { let _g = LOG.lock(); std::fs::OpenOptions::new().append(true).create(true).open(&f).and_then(|mut o| writeln!(o, "{}", serde_json::to_string(&(req, &b)).unwrap())).map_err(|e| format!("{f}: {e}"))? }
    Ok(b)
}

enum Conn { Lite(rusqlite::Connection), /// the flag: inside a transaction
    My(Box<mysql::Conn>, bool) }
thread_local! { static DBS: RefCell<HashMap<String, Conn>> = RefCell::new(HashMap::new()); }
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
    if at.starts_with("mysql://") { let o = mysql::OptsBuilder::from_opts(mysql::Opts::from_url(at).map_err(|_| "ZURVAN_DB is not a valid mysql:// address")?).tcp_connect_timeout(Some(Duration::from_secs(10))).init(vec!["SET NAMES utf8mb4", "SET SESSION default_storage_engine = InnoDB"]); return mysql::Conn::new(o).and_then(|mut c| { unicode(&mut c)?; Ok(Conn::My(Box::new(c), false)) }).map_err(|e| format!("database: {}", match e { mysql::Error::MySqlError(e) => e.message, _ => "cannot connect".into() })) }
    let c = rusqlite::Connection::open(at).map_err(|e| format!("{at}: {e}"))?; c.busy_timeout(Duration::from_secs(10)).map_err(|e| e.to_string())?; let _ = c.pragma_update(None, "journal_mode", "WAL"); let _ = c.pragma_update(None, "foreign_keys", true); Ok(Conn::Lite(c))
}
enum A { Null, Int(i64), Num(f64), Text(String) }
fn db_args(v: u64) -> Vec<A> { items(v).iter().map(|x| match tag(*x) { 0 => A::Null, 2 => A::Num(f64::from_bits(fields(*x)[0])), 3 => A::Text(text(fields(*x)[0]).into()), _ => A::Int(fields(*x)[0] as i64) }).collect() }
/// Rows as JSON, changed rows, last new id.
fn db(sql: &str, args: Vec<A>) -> Result<(String, u64, u64), String> {
    use serde_json::Value as J; let at = db_name();
    DBS.with(|d| {
        let mut d = d.borrow_mut(); if !d.contains_key(&at) { d.insert(at.clone(), open(&at)?); }
        let r = match d.get_mut(&at).unwrap() {
            Conn::Lite(c) => {
                use rusqlite::types::{Value as V, ValueRef as R}; let args = args.into_iter().map(|a| match a { A::Null => V::Null, A::Int(i) => V::Integer(i), A::Num(n) => V::Real(n), A::Text(t) => V::Text(t) }); let mut out = vec![];
                { let mut q = c.prepare_cached(sql).map_err(|e| e.to_string())?; let names: Vec<String> = q.column_names().into_iter().map(|s| s.to_string()).collect(); let mut rows = q.query(rusqlite::params_from_iter(args)).map_err(|e| e.to_string())?;
                while let Some(r) = rows.next().map_err(|e| e.to_string())? { let mut o = serde_json::Map::new(); for (i, n) in names.iter().enumerate() { o.insert(n.clone(), match r.get_ref(i).map_err(|e| e.to_string())? { R::Null => J::Null, R::Integer(x) => x.into(), R::Real(x) => x.into(), R::Text(t) => String::from_utf8_lossy(t).into(), R::Blob(b) => crate::native::b64(b).into() }); } out.push(J::Object(o)) } }
                (J::Array(out).to_string(), c.changes(), c.last_insert_rowid() as u64)
            }
            Conn::My(c, open) => {
                use mysql::{Value as V, prelude::Queryable}; let args: Vec<V> = args.into_iter().map(|a| match a { A::Null => V::NULL, A::Int(i) => V::Int(i), A::Num(n) => V::Double(n), A::Text(t) => V::Bytes(t.into_bytes()) }).collect(); let word = sql.trim_start().split(|c: char| !c.is_ascii_alphabetic()).next().unwrap_or("").to_uppercase(); let mut out = vec![];
                fn row(r: mysql::Row, out: &mut Vec<J>) { let cs = r.columns(); let mut o = serde_json::Map::new(); for (k, v) in cs.iter().zip(r.unwrap()) { let bin = k.character_set() == 63 && k.column_type().is_character_type(); o.insert(k.name_str().into_owned(), match v { V::NULL => J::Null, V::Int(x) => x.into(), V::UInt(x) => x.into(), V::Float(x) => (x as f64).into(), V::Double(x) => x.into(), V::Bytes(b) => if bin { crate::native::b64(&b).into() } else { String::from_utf8_lossy(&b).into() }, V::Date(y, m, d, h, i, s, _) => format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02}:{s:02}").into(), V::Time(n, d, h, i, s, _) => format!("{}{:02}:{i:02}:{s:02}", if n { "-" } else { "" }, d * 24 + h as u32).into() }); } out.push(J::Object(o)) }
                let e = |e: mysql::Error| match e { mysql::Error::MySqlError(e) => if e.code == 1213 || e.code == 1205 { format!("%again{}", e.message) } else { e.message }, mysql::Error::IoError(_) => "%lost".into(), e => e.to_string() };
                // transaction words cannot be prepared
                if ["BEGIN", "COMMIT", "ROLLBACK", "START"].contains(&word.as_str()) && args.is_empty() { let r = c.query_drop(sql).map_err(e); *open = word == "BEGIN" || word == "START"; if r.is_err() { d.remove(&at); } r?; return Ok(("[]".into(), 0, 0)) }
                // two writers blocked each other: the server undid this statement and asks to repeat it.
                // Inside a transaction everything before it is undone too, so there the program has to decide.
                let mut tries = 0; let r = loop {
                    out.clear(); let r = c.exec_iter(sql, args.clone()).map_err(e).and_then(|mut q| { let n = (q.affected_rows(), q.last_insert_id().unwrap_or(0)); for r in q.by_ref() { row(r.map_err(e)?, &mut out) } Ok(n) });
                    match r { Err(m) if m.starts_with("%again") => { if *open || tries == 8 { *open = false; break Err(m[6..].to_string()) } tries += 1; std::thread::sleep(Duration::from_millis(5 << tries.min(6))) } r => break r }
                };
                match r { Ok((n, i)) => (J::Array(out).to_string(), n, i), Err(m) => { if m == "%lost" { d.remove(&at); return Err("the connection to the database was lost".into()) } return Err(m) } }
            }
        }; Ok(r)
    })
}

/// The CGI request that `main` already read while looking for a copy in memory.
pub static PENDING: Mutex<Option<cgi::Cgi>> = Mutex::new(None);
struct Req { method: String, path: String, query: String, headers: Pairs, body: String }
/// A body that is no text travels as base64, with the header `%bytes`, which nobody can send from outside.
fn body(b: Vec<u8>, h: &mut Pairs) -> String { h.retain(|h| !h.0.starts_with('%')); String::from_utf8(b).unwrap_or_else(|e| { h.push(("%bytes".into(), "1".into())); crate::native::b64(e.as_bytes()) }) }
pub fn decode(s: &str, plus: bool) -> String { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { match b[i] { b'%' if i + 2 < b.len() && s.is_char_boundary(i + 1) && s.is_char_boundary(i + 3) && u8::from_str_radix(&s[i + 1..i + 3], 16).is_ok() => { o.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap()); i += 2 } b'+' if plus => o.push(b' '), x => o.push(x) } i += 1 } String::from_utf8_lossy(&o).into_owned() }
/// One request on its own memory: a mistake in it ends only this request.
fn answer(l: &Loaded, f: u32, r: Req) -> (u16, Pairs, Vec<u8>) {
    let mut c = l.ctx(); c.stack(if cgi::is_cgi() { 1 << 20 } else { WEB_STACK - (64 << 10) }); let q: Pairs = r.query.split('&').filter(|x| !x.is_empty()).map(|p| { let (k, v) = p.split_once('=').unwrap_or((p, "")); (decode(k, true), decode(v, true)) }).collect();
    let line = format!("{} {}", r.method, r.path); let (m, p) = (c.str(&r.method), c.str(&r.path)); let q = str_map(&mut c, q); let h = str_map(&mut c, r.headers); let b = c.str(&r.body); let req = c.rec(0, 0b11111, &[m, p, q, h, b]);
    let o = (c.call)(&mut c, f, &[0, req]); c.flush();
    if c.trap != 0 { cgi::log(&format!("{line}: stopped at {}: {}", c.place(), c.msg)); return (500, vec![("content-type".into(), "application/json".into())], "{\"error\":\"internal error\"}".into()) }
    let v = fields(o); let s = v[0] as i64; let mut h = text_pairs(v[1]); let n = h.len(); h.retain(|h| h.0 != "%bytes"); let b = if h.len() < n { crate::native::unb64(text(v[2])).unwrap_or_default() } else { text(v[2]).into() }; (if (100..1000).contains(&s) { s as u16 } else { 500 }, h, b)
}
fn serve(c: &mut Ctx, port: i64, h: u64) -> Result<(), String> {
    if !fields(h).is_empty() || !c.prov_stack.is_empty() { return Err("serve: the handler must be a plain function, outside of `provide`; every request runs on its own memory".into()) }
    let f = tag(h) as u32; let l: &'static Loaded = unsafe { &*(c.engine as *const Loaded) }; let max = 16 << 20;
    if cgi::is_cgi() {
        let mut r = PENDING.lock().unwrap().take().map_or_else(cgi::read, Ok)?; let body = body(r.body, &mut r.headers);
        let (s, h, b) = answer(l, f, Req { method: r.method, path: r.path, query: r.query, headers: r.headers, body }); cgi::write(s, &h, &b); return Ok(());
    }
    let port = u16::try_from(port).map_err(|_| format!("{port} is not a port"))?; let host = std::env::var("ZURVAN_HOST").unwrap_or("127.0.0.1".into());
    RT.block_on(async move {
        let app = axum::Router::new().fallback(move |r: axum::extract::Request| async move {
            let (p, b) = r.into_parts(); let plain = |s: u16, m: &str| axum::http::Response::builder().status(s).body(axum::body::Body::from(m.to_string())).unwrap();
            let Ok(b) = axum::body::to_bytes(b, max).await else { return plain(413, "too large") }; let mut headers: Pairs = p.headers.iter().map(|(k, v)| (k.to_string(), String::from_utf8_lossy(v.as_bytes()).into_owned())).collect(); let body = body(b.to_vec(), &mut headers);
            let q = Req { method: p.method.to_string(), path: decode(p.uri.path(), false), query: p.uri.query().unwrap_or("").into(), headers, body };
            let Ok((s, h, b)) = tokio::task::spawn_blocking(move || answer(l, f, q)).await else { return plain(500, "internal error") };
            let mut o = axum::http::Response::builder().status(s); for (k, v) in h { if let (Ok(k), Ok(v)) = (axum::http::HeaderName::try_from(k), axum::http::HeaderValue::from_str(&v)) { o = o.header(k, v) } } o.body(axum::body::Body::from(b)).unwrap_or_else(|_| plain(500, "internal error"))
        });
        #[cfg(unix)] if let Some(p) = std::env::var_os("ZURVAN_SOCKET") {
            // stays while there is work, ends after a quiet time or when a new version was uploaded
            use std::sync::atomic::{AtomicU64, Ordering::Relaxed}; static LAST: AtomicU64 = AtomicU64::new(0); let t0 = std::time::Instant::now(); let p = std::path::PathBuf::from(p); let tmp = p.with_extension(std::process::id().to_string()); let _ = std::fs::remove_file(&tmp); let l = tokio::net::UnixListener::bind(&tmp).map_err(|e| e.to_string())?; std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
            let quiet = std::env::var("ZURVAN_QUIET").ok().and_then(|v| v.parse().ok()).unwrap_or(600u64); let app = app.layer(axum::middleware::map_request(move |r: axum::extract::Request| async move { LAST.store(t0.elapsed().as_secs(), Relaxed); r })); let q = p.clone();
            let end = async move { loop { tokio::time::sleep(Duration::from_secs(5)).await; if t0.elapsed().as_secs() - LAST.load(Relaxed) > quiet || cgi::socket().is_none_or(|x| x != q) { return } } }; axum::serve(l, app).with_graceful_shutdown(end).await.map_err(|e| e.to_string())?; let _ = std::fs::remove_file(&p); return Ok(());
        }
        let l = tokio::net::TcpListener::bind((host.as_str(), port)).await.map_err(|e| format!("port {port}: {e}"))?; eprintln!("listening on http://{}", l.local_addr().map_err(|e| e.to_string())?); axum::serve(l, app).await.map_err(|e| e.to_string())
    })
}

pub const TABLE: &[(&str, F)] = &[
    ("Http.send", |c, a| { let r = send(text(a[0]), text(a[1]), text_pairs(a[2]), text(a[3]).into()); c.res(r, |c, r| (response(c, r), true)) }),
    ("Ai.chat", |c, a| { let r = chat(text(a[0])); c.res(r, |c, s| (c.str(&s), true)) }),
    ("Db.run", |c, a| { let r = db(text(a[0]), db_args(a[1])); c.res(r, |c, s| (c.str(&s.0), true)) }),
    ("Db.change", |c, a| { let r = db(text(a[0]), db_args(a[1])); c.res(r, |c, s| (c.rec(0, 0, &[s.1, s.2]), true)) }),
    ("Db.kind", |c, _| c.str(if db_name().starts_with("mysql://") { "mysql" } else { "sqlite" })),
    ("serve", |c, a| { c.flush(); let r = serve(c, a[0] as i64, a[1]); c.res(r, |_, _| (0, false)) }),
    ("path_match_", |c, a| { let (p, q) = (text(a[0]), text(a[1])); let (p, q): (Vec<_>, Vec<_>) = (p.trim_matches('/').split('/').collect(), q.trim_matches('/').split('/').collect()); let mut m = vec![]; let rest = p.last().is_some_and(|x| x.ends_with("...}")); if if rest { q.len() < p.len() } else { p.len() != q.len() } { return 1 } if rest { let n = p.len() - 1; if q[n..].iter().all(|x| x.is_empty()) { return 1 } m.push((p[n][1..p[n].len() - 4].to_string(), q[n..].join("/"))) } for (x, y) in p.iter().take(p.len() - rest as usize).zip(q) { if let Some(n) = x.strip_prefix('{').and_then(|x| x.strip_suffix('}')) { if y.is_empty() { return 1 } m.push((n.to_string(), y.to_string())) } else if *x != y { return 1 } } let m = str_map(c, m); c.some(m, true) }),
];
