//! `Tcp`: plain and encrypted connections. Redis, mail and other protocols are written in Zurvan on top of it.
use crate::{native::raw_bytes, rt::*, svc::{RT, soon}};
use std::{collections::HashMap, sync::{Arc, LazyLock, atomic::{AtomicI64, Ordering::SeqCst}}, time::{Duration, Instant}};
use tokio::{io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadHalf, WriteHalf}, net::TcpStream, sync::Mutex, time::timeout};
trait Both: AsyncRead + AsyncWrite + Send + Unpin {} impl<T: AsyncRead + AsyncWrite + Send + Unpin> Both for T {}
type Way = Box<dyn Both>;
/// Two halves, so that one task can listen while another one speaks.
struct Line { ear: Mutex<Option<ReadHalf<Way>>>, mouth: Mutex<Option<WriteHalf<Way>>>, used: std::sync::Mutex<Instant> }
type Shared = Arc<Line>;
const CLOSED: &str = "this connection is closed";
static LINES: LazyLock<std::sync::Mutex<HashMap<i64, Shared>>> = LazyLock::new(Default::default);
const FORGET: Duration = Duration::from_secs(900); const WAIT: Duration = Duration::from_secs(20);
fn line(id: i64) -> Result<Shared, String> { LINES.lock().unwrap().get(&id).cloned().ok_or(CLOSED.into()) }
fn why(host: &str, e: std::io::Error) -> String { use std::io::ErrorKind::*; format!("{host}: {}", match e.kind() { ConnectionRefused => "nobody answers at this port".into(), ConnectionReset | BrokenPipe | UnexpectedEof | ConnectionAborted => "the other side hung up".into(), TimedOut => "no answer in time".into(), _ => e.to_string() }) }
async fn lock(t: Way, host: &str) -> Result<Box<dyn Both>, String> {
    static TLS: LazyLock<Result<tokio_rustls::TlsConnector, String>> = LazyLock::new(|| { use rustls_platform_verifier::BuilderVerifierExt; let p = Arc::new(rustls::crypto::ring::default_provider()); Ok(Arc::new(rustls::ClientConfig::builder_with_provider(p).with_safe_default_protocol_versions().map_err(|e| e.to_string())?.with_platform_verifier().map_err(|e| e.to_string())?.with_no_client_auth()).into()) });
    let name = rustls::pki_types::ServerName::try_from(host.to_string()).map_err(|_| format!("{host} is not a host name"))?; let c = TLS.as_ref().map_err(|e| e.clone())?; let s = timeout(WAIT, c.connect(name, t)).await.map_err(|_| format!("{host}: no answer in time"))?.map_err(|e| format!("{host}: no safe connection: {e}"))?; Ok(Box::new(s))
}
/// ZURVAN_PROXY=socks5h://127.0.0.1:9050 sends everything through Tor (or another SOCKS5 proxy), names too: this computer
/// never asks for the address itself. When the proxy is not there, nothing is sent at all.
pub fn proxy() -> Result<Option<(String, u16)>, String> {
    let Some(v) = std::env::var("ZURVAN_PROXY").ok().filter(|v| !v.is_empty()) else { return Ok(None) }; let bad = || "ZURVAN_PROXY: expected socks5h://127.0.0.1:9050".to_string();
    let a = v.strip_prefix("socks5h://").or_else(|| v.strip_prefix("socks5://")).ok_or_else(bad)?.trim_end_matches('/'); let (h, p) = a.rsplit_once(':').ok_or_else(bad)?; if h.is_empty() || h.contains('@') { return Err(bad()) } Ok(Some((h.into(), p.parse().map_err(|_| bad())?)))
}
async fn reach(host: &str, port: u16) -> Result<TcpStream, String> {
    let Some((ph, pp)) = proxy()? else { return timeout(WAIT, TcpStream::connect((host, port))).await.map_err(|_| format!("{host}: no answer in time"))?.map_err(|e| why(host, e)) };
    if host.len() > 255 { return Err("this host name is too long".into()) } let go = async { let mut t = TcpStream::connect((ph.as_str(), pp)).await.map_err(|e| why("the proxy", e))?; let e = |e| why("the proxy", e); let mut b = [0u8; 262];
        t.write_all(&[5, 1, 0]).await.map_err(e)?; t.read_exact(&mut b[..2]).await.map_err(e)?; if b[..2] != [5, 0] { return Err("the proxy speaks no SOCKS5, or wants a password".to_string()) }
        let mut q = vec![5, 1, 0, 3, host.len() as u8]; q.extend(host.as_bytes()); q.extend(port.to_be_bytes()); t.write_all(&q).await.map_err(e)?; t.read_exact(&mut b[..4]).await.map_err(e)?; if b[1] != 0 { return Err(format!("{host}: the proxy could not reach it ({})", match b[1] { 2 => "not allowed", 3 | 4 => "not reachable", 5 => "nobody answers at this port", 6 => "no answer in time", _ => "it did not say why" })) }
        let n = match b[3] { 1 => 4, 4 => 16, 3 => { t.read_exact(&mut b[..1]).await.map_err(e)?; b[0] as usize } _ => return Err("the proxy gave an answer that makes no sense".into()) }; t.read_exact(&mut b[..n + 2]).await.map_err(e)?; Ok(t) };
    timeout(WAIT * 3, go).await.map_err(|_| format!("{host}: no answer in time"))?
}
async fn open(host: String, port: i64, secure: bool) -> Result<i64, String> {
    static N: AtomicI64 = AtomicI64::new(1);
    // `unix:/run/x.sock` is a door on this computer; it never goes through a proxy
    #[cfg(unix)] let near: Option<Way> = if let Some(p) = host.strip_prefix("unix:") { if !p.starts_with('/') || secure { return Err(format!("{host}: expected unix:/a/path, without encryption")) } Some(Box::new(tokio::net::UnixStream::connect(p).await.map_err(|e| why(&host, e))?)) } else { None };
    #[cfg(not(unix))] let near: Option<Way> = None;
    let t: Way = if let Some(t) = near { t } else { let port = u16::try_from(port).map_err(|_| format!("{port} is not a port"))?; let t = reach(&host, port).await?; let _ = t.set_nodelay(true); if secure { lock(Box::new(t), &host).await? } else { Box::new(t) } }; let (r, w) = tokio::io::split(t); let l = Line { ear: Mutex::new(Some(r)), mouth: Mutex::new(Some(w)), used: std::sync::Mutex::new(Instant::now()) }; let id = N.fetch_add(1, SeqCst);
    // a program that forgets to close does not keep connections for ever
    let mut g = LINES.lock().unwrap(); g.retain(|_, l| l.used.lock().unwrap().elapsed() < FORGET || Arc::strong_count(l) > 1); g.insert(id, Arc::new(l)); Ok(id)
}
pub const TABLE: &[(&str, F)] = &[
    ("Tcp.open", |c, a| { if c.op.is_none() { if let Err(e) = c.host_ok("Tcp", text(a[0])) { return c.bad(e) } } let w = open(text(a[0]).into(), a[1] as i64, a[2] != 0); soon(c, w, |c, r| c.res(r, |_, i| (i as u64, false))) }),
    ("Tcp.secure", |c, a| { let (id, host) = (a[0] as i64, text(a[1]).to_string()); soon(c, async move { let l = line(id)?; let (mut r, mut w) = (l.ear.lock().await, l.mouth.lock().await); let t = r.take().ok_or(CLOSED)?.unsplit(w.take().ok_or(CLOSED)?); let (a, b) = tokio::io::split(lock(t, &host).await?); *r = Some(a); *w = Some(b); Ok::<_, String>(()) }, |c, r| c.res(r, |_, _| (0, false))) }),
    ("Tcp.send", |c, a| { let (id, b) = (a[0] as i64, raw_bytes(a[1])); soon(c, async move { let l = line(id)?; *l.used.lock().unwrap() = Instant::now(); let mut g = l.mouth.lock().await; let w = g.as_mut().ok_or(CLOSED)?; timeout(WAIT, async { w.write_all(&b).await?; w.flush().await }).await.map_err(|_| "no answer in time".to_string())?.map_err(|e| why("sending", e)) }, |c, r| c.res(r, |_, _| (0, false))) }),
    ("Tcp.receive", |c, a| { let (id, ms) = (a[0] as i64, (a[1] as i64).clamp(1, 86_400_000) as u64); soon(c, async move { let l = line(id)?; *l.used.lock().unwrap() = Instant::now(); let mut g = l.ear.lock().await; let w = g.as_mut().ok_or(CLOSED)?; let mut b = vec![0; 64 << 10]; let n = timeout(Duration::from_millis(ms), w.read(&mut b)).await.map_err(|_| "no answer in time".to_string())?.map_err(|e| why("receiving", e))?; b.truncate(n); Ok::<_, String>(b) }, |c, r| c.res(r, |c, b| (crate::native::give(c, b), true))) }),
    ("Tcp.close", |_, a| { let id = a[0] as i64; if let Some(l) = LINES.lock().unwrap().remove(&id) { RT.spawn(async move { if let Some(mut w) = l.mouth.lock().await.take() { let _ = w.shutdown().await; } }); } 0 }),
];
