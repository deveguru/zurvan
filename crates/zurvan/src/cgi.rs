//! Shared hosting. The web server starts a CGI program for every request; that program is tiny work here:
//! it hands the request to a copy of itself that stays in memory (over a private socket) and starts that copy when needed.
//! No terminal, no cron job and no open port are needed. When a host forbids this, every request is simply answered directly.
use std::io::{Read, Write};
#[cfg(unix)] use std::time::Duration;
pub const MAX_BODY: u64 = 16 << 20;
pub struct Cgi { pub method: String, pub path: String, pub query: String, pub headers: Vec<(String, String)>, pub body: Vec<u8> }
pub fn is_cgi() -> bool { std::env::var_os("GATEWAY_INTERFACE").is_some() && std::env::var_os("ZURVAN_SOCKET").is_none() }
/// Settings of the program: KEY=VALUE lines in the file named by ZURVAN_ENV_FILE. Keep that file outside the web folder.
pub fn load_env() -> Result<(), String> {
    // many hosts clear the environment, so `zurvan deploy` puts the file where the program can find it by its own folder
    let near = || { let me = std::env::current_exe().ok()?; let n = format!("{}.env", me.parent()?.to_str()?.replace('/', "_")); me.ancestors().skip(1).map(|d| d.join(".zurvan").join(&n)).find(|p| p.is_file()).map(|p| p.to_string_lossy().into_owned()) };
    let Some(f) = std::env::var("ZURVAN_ENV_FILE").ok().or_else(near) else { return Ok(()) }; let t = std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?;
    for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) { let Some((k, v)) = l.split_once('=') else { return Err(format!("{f}: expected KEY=VALUE")) }; if std::env::var_os(k.trim()).is_none() { unsafe { std::env::set_var(k.trim(), v.trim()) } } } Ok(())
}
/// A line for the owner of the program. The error output of a CGI program ends up in a file that many hosts do not show, so there it also goes to ~/.zurvan/log.txt.
pub fn log(line: &str) { eprintln!("{line}"); #[cfg(unix)] if is_cgi() { if let Some(p) = socket() { let p = p.with_file_name("log.txt"); if std::fs::metadata(&p).map_or(0, |m| m.len()) < 5 << 20 { if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{line}"); } } } } }
pub fn read() -> Result<Cgi, String> {
    let e = |k: &str| std::env::var(k).unwrap_or_default(); let n = e("CONTENT_LENGTH").parse::<u64>().unwrap_or(0); if n > MAX_BODY { return Err("too large".into()) } let mut body = vec![]; std::io::stdin().take(n).read_to_end(&mut body).map_err(|e| e.to_string())?;
    let mut headers: Vec<_> = std::env::vars_os().filter_map(|(k, v)| Some((k.into_string().ok()?, v.into_string().ok()?))).filter_map(|(k, v)| k.strip_prefix("HTTP_").map(|k| (k.to_lowercase().replace('_', "-"), v))).filter(|h| !["connection", "proxy", "transfer-encoding", "content-length"].contains(&h.0.as_str())).collect();
    if !e("CONTENT_TYPE").is_empty() { headers.push(("content-type".into(), e("CONTENT_TYPE"))) } if !headers.iter().any(|h| h.0 == "authorization") { let a = e("REDIRECT_HTTP_AUTHORIZATION"); if !a.is_empty() { headers.push(("authorization".into(), a)) } } headers.retain(|h| h.0 != "x-client-ip"); headers.push(("x-client-ip".into(), e("REMOTE_ADDR")));
    Ok(Cgi { method: e("REQUEST_METHOD"), path: Some(e("PATH_INFO")).filter(|p| !p.is_empty()).unwrap_or("/".into()), query: e("QUERY_STRING"), headers, body })
}
pub fn write(status: u16, headers: &[(String, String)], body: &[u8]) { let clean = |s: &str| s.replace(['\r', '\n'], " "); let mut o = format!("Status: {status}\r\n"); for (k, v) in headers { o += &format!("{}: {}\r\n", clean(k), clean(v)) } o += "\r\n"; let mut h = std::io::stdout().lock(); let _ = h.write_all(o.as_bytes()).and_then(|_| h.write_all(body)).and_then(|_| h.flush()); }

/// The next piece of an answer that goes on. False: nobody reads it any more.
pub fn more(b: &[u8]) -> bool { let mut h = std::io::stdout().lock(); h.write_all(b).and_then(|_| h.flush()).is_ok() }

#[cfg(unix)] pub fn socket() -> Option<std::path::PathBuf> {
    use std::os::unix::fs::{DirBuilderExt, MetadataExt}; if std::env::var("ZURVAN_STAY").is_ok_and(|v| v == "0") { return None }
    let me = std::env::current_exe().ok()?; let m = std::fs::metadata(&me).ok()?; let home = std::env::var("HOME").ok().filter(|h| !h.is_empty()).map(Into::into).or_else(|| me.ancestors().nth(3).map(|p| p.to_path_buf()))?; let d = home.join(".zurvan"); let _ = std::fs::DirBuilder::new().mode(0o700).create(&d); let md = std::fs::metadata(&d).ok()?; if md.mode() & 0o077 != 0 || md.uid() != m.uid() { return None }
    // a new upload is a new program: it gets its own socket and the old copy ends by itself
    Some(d.join(format!("{:x}-{:x}-{:x}.sock", m.ino(), m.mtime(), m.size())))
}
/// Lets the copy in memory answer. None: there is none (now), the caller answers this request itself.
#[cfg(unix)] pub fn forward(r: &Cgi) -> Option<()> {
    use std::os::unix::{net::UnixStream, process::CommandExt}; let p = socket()?;
    let Ok(mut s) = UnixStream::connect(&p) else {
        let lock = p.with_extension("start"); if std::fs::metadata(&lock).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|e| e < Duration::from_secs(20))) { return None } let _ = std::fs::write(&lock, b"");
        let mut c = std::process::Command::new(std::env::current_exe().ok()?); for (k, _) in std::env::vars_os() { let n = k.to_string_lossy(); if n.starts_with("HTTP_") || ["GATEWAY_INTERFACE", "QUERY_STRING", "REQUEST_METHOD", "REQUEST_URI", "PATH_INFO", "PATH_TRANSLATED", "CONTENT_LENGTH", "CONTENT_TYPE", "REMOTE_ADDR", "REMOTE_PORT"].contains(&&*n) { c.env_remove(k); } }
        let log = std::fs::OpenOptions::new().create(true).append(true).open(p.with_file_name("log.txt")).ok(); let null = std::process::Stdio::null;
        let _ = c.env("ZURVAN_SOCKET", &p).process_group(0).current_dir(p.parent()?).stdin(null()).stdout(null()).stderr(log.map_or_else(null, Into::into)).spawn(); return None;
    };
    let _ = s.set_read_timeout(Some(Duration::from_secs(300))); let q = if r.query.is_empty() { String::new() } else { format!("?{}", r.query) }; let path: String = r.path.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect();
    let mut h = format!("{} {path}{q} HTTP/1.0\r\nconnection: close\r\ncontent-length: {}\r\n", r.method, r.body.len()); let mut host = false; for (k, v) in &r.headers { if k == "host" { host = true } h += &format!("{k}: {}\r\n", v.replace(['\r', '\n'], " ")) } if !host { h += "host: local\r\n" } h += "\r\n";
    s.write_all(h.as_bytes()).ok()?; s.write_all(&r.body).ok()?; let (mut o, mut b) = (vec![], vec![0; 16 << 10]); let i = loop { let n = s.read(&mut b).ok()?; if n == 0 { return None } o.extend_from_slice(&b[..n]); if let Some(i) = o.windows(4).position(|w| w == b"\r\n\r\n") { break i } }; let head = std::str::from_utf8(&o[..i]).ok()?; let mut l = head.split("\r\n"); let st = l.next()?.split(' ').nth(1)?.parse().ok()?;
    let hs: Vec<_> = l.filter_map(|x| x.split_once(": ")).filter(|x| !["connection", "transfer-encoding"].contains(&x.0)).map(|x| (x.0.to_string(), x.1.to_string())).collect(); write(st, &hs, &o[i + 4..]);
    // an answer may go on for long, so every piece is passed on when it comes
    while let Ok(n) = s.read(&mut b) { if n == 0 || !more(&b[..n]) { break } } Some(())
}
#[cfg(not(unix))] pub fn forward(_: &Cgi) -> Option<()> { None }
