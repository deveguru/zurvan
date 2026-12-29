//! `zurvan service online`: the door of a server. It listens on 80 and 443, gets certificates by itself (ACME, as Let's Encrypt
//! and others speak it, RFC 8555) and hands every request to the site it belongs to. It runs without rights of its own except
//! for opening these two ports.
use crate::svc::RT; use base64::Engine as _; use ring::{rand::SystemRandom, signature::{ECDSA_P256_SHA256_ASN1_SIGNING, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair}}; use serde_json::{Value as J, json}; use sha2::Digest;
use std::{collections::HashMap, fs, path::{Path, PathBuf}, sync::{Arc, LazyLock, Mutex, RwLock}, time::{Duration, SystemTime, UNIX_EPOCH}};
fn b64(b: &[u8]) -> String { base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b) }
fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }
pub const LETS_ENCRYPT: &str = "https://acme-v02.api.letsencrypt.org/directory";

// ---- DER, just as much as a request for a certificate needs
fn der(tag: u8, parts: &[&[u8]]) -> Vec<u8> { let n: usize = parts.iter().map(|p| p.len()).sum(); let mut o = vec![tag]; if n < 128 { o.push(n as u8) } else { let b = n.to_be_bytes(); let z = b.iter().take_while(|x| **x == 0).count(); o.push(0x80 | (b.len() - z) as u8); o.extend(&b[z..]) } for p in parts { o.extend(*p) } o }
/// One element: its tag, what is in it, and what comes after it.
fn open(b: &[u8]) -> Option<(u8, &[u8], &[u8])> { let (t, l) = (*b.first()?, *b.get(1)? as usize); let (n, at) = if l < 128 { (l, 2) } else { let k = l & 127; if k == 0 || k > 4 { return None } (b.get(2..2 + k)?.iter().fold(0usize, |a, x| a << 8 | *x as usize), 2 + k) }; let end = at.checked_add(n)?; Some((t, b.get(at..end)?, &b[end..])) }
/// A request that names the domains; `key` signs it.
fn request(key: &EcdsaKeyPair, names: &[String]) -> Result<Vec<u8>, String> {
    let alg = der(0x30, &[&[0x06, 7, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 2, 1], &[0x06, 8, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 3, 1, 7]]); let public = der(0x30, &[&alg, &der(3, &[&[0], key.public_key().as_ref()])]);
    let list: Vec<Vec<u8>> = names.iter().map(|n| der(0x82, &[n.as_bytes()])).collect(); let san = der(0x30, &list.iter().map(|x| x.as_slice()).collect::<Vec<_>>()); let ext = der(0x30, &[&der(0x30, &[&[0x06, 3, 0x55, 0x1D, 0x11], &der(4, &[&san])])]);
    let more = der(0xA0, &[&der(0x30, &[&[0x06, 9, 0x2A, 0x86, 0x48, 0x86, 0xF7, 0x0D, 1, 9, 0x0E], &der(0x31, &[&ext])])]); let body = der(0x30, &[&[2, 1, 0], &der(0x30, &[]), &public, &more]);
    let sig = key.sign(&SystemRandom::new(), &body).map_err(|_| "cannot sign")?; Ok(der(0x30, &[&body, &der(0x30, &[&[0x06, 8, 0x2A, 0x86, 0x48, 0xCE, 0x3D, 4, 3, 2]]), &der(3, &[&[0], sig.as_ref()])]))
}
/// From when until when a certificate counts.
fn valid(cert: &[u8]) -> Option<(u64, u64)> {
    let (_, c, _) = open(cert)?; let (_, mut t, _) = open(c)?; if *t.first()? == 0xA0 { t = open(t)?.2 } for _ in 0..3 { t = open(t)?.2 } let (_, v, _) = open(t)?; let (k1, a, rest) = open(v)?; let (k2, b, _) = open(rest)?;
    let time = |k: u8, s: &[u8]| -> Option<u64> { let s = std::str::from_utf8(s).ok()?; let (y, r) = if k == 0x17 { let y: i64 = s.get(..2)?.parse().ok()?; (if y < 50 { 2000 + y } else { 1900 + y }, s.get(2..)?) } else { (s.get(..4)?.parse().ok()?, s.get(4..)?) }; let n = |i: usize| r.get(i..i + 2)?.parse::<i64>().ok(); let (m, d) = (n(0)?, n(2)?); let (y2, m2) = if m > 2 { (y, m - 3) } else { (y - 1, m + 9) }; let era = y2.div_euclid(400); let yoe = y2 - era * 400; let days = era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * m2 + 2) / 5 + d - 1 - 719468; u64::try_from(days * 86400 + n(4)? * 3600 + n(6)? * 60 + n(8)?).ok() }; Some((time(k1, a)?, time(k2, b)?))
}
/// Until when the certificate of a site counts, in seconds.
pub fn until(dir: &Path, name: &str) -> Option<u64> { let t = fs::read_to_string(dir.join(format!("{name}.pem"))).ok()?; Some(valid(pem(&t).first()?)?.1) }
fn new_key(at: &Path) -> Result<Vec<u8>, String> { if let Ok(b) = fs::read(at) { return Ok(b) } let k = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &SystemRandom::new()).map_err(|_| "cannot make a key")?.as_ref().to_vec(); keep(at, &k)?; Ok(k) }
/// Written beside it first, so a power cut never leaves half a file; nobody else may read it.
fn keep(at: &Path, b: &[u8]) -> Result<(), String> { let t = at.with_extension("new"); let e = |e: std::io::Error| format!("{}: {e}", at.display()); { let mut o = fs::OpenOptions::new(); o.write(true).create(true).truncate(true); #[cfg(unix)] { use std::os::unix::fs::OpenOptionsExt; o.mode(0o600); } use std::io::Write; let mut f = o.open(&t).map_err(e)?; f.write_all(b).and_then(|_| f.sync_all()).map_err(e)?; } fs::rename(&t, at).map_err(e) }

// ---- ACME
/// The answers that the authority asks for on port 80.
static PROOFS: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(Default::default);
struct Acme { web: reqwest::Client, dir: J, key: EcdsaKeyPair, jwk: J, kid: Option<String>, nonce: Option<String> }
impl Acme {
    async fn start(dir: &str, key: &[u8]) -> Result<Acme, String> {
        let mut b = reqwest::Client::builder().user_agent("zurvan").timeout(Duration::from_secs(30)).https_only(true); if let Some(f) = std::env::var_os("ZURVAN_ACME_CA") { b = b.add_root_certificate(reqwest::Certificate::from_pem(&fs::read(f).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?) }
        let web = b.build().map_err(|e| e.to_string())?; let dir = web.get(dir).send().await.map_err(|_| "cannot reach the certificate authority")?.json().await.map_err(|_| "the certificate authority gave no list of addresses")?;
        let key = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, key, &SystemRandom::new()).map_err(|_| "the account key is damaged")?; let p = key.public_key().as_ref(); let jwk = json!({"crv": "P-256", "kty": "EC", "x": b64(&p[1..33]), "y": b64(&p[33..65])}); Ok(Acme { web, dir, key, jwk, kid: None, nonce: None })
    }
    /// The fingerprint of the account key; the members of `jwk` are in the order of the alphabet, as RFC 7638 wants.
    fn thumb(&self) -> String { b64(&sha2::Sha256::digest(format!(r#"{{"crv":"P-256","kty":"EC","x":{},"y":{}}}"#, self.jwk["x"], self.jwk["y"]))) }
    async fn post(&mut self, url: &str, body: Option<&J>) -> Result<(J, Option<String>, String), String> {
        for _ in 0..4 {
            let nonce = match self.nonce.take() { Some(n) => n, None => { let r = self.web.head(self.dir["newNonce"].as_str().unwrap_or("")).send().await.map_err(|_| "cannot reach the certificate authority")?; r.headers().get("replay-nonce").and_then(|h| h.to_str().ok()).ok_or("the certificate authority gave no nonce")?.to_string() } };
            let mut head = json!({"alg": "ES256", "nonce": nonce, "url": url}); match &self.kid { Some(k) => head["kid"] = k.clone().into(), None => head["jwk"] = self.jwk.clone() } let (h, p) = (b64(head.to_string().as_bytes()), body.map_or(String::new(), |b| b64(b.to_string().as_bytes()))); let sig = self.key.sign(&SystemRandom::new(), format!("{h}.{p}").as_bytes()).map_err(|_| "cannot sign")?;
            let r = self.web.post(url).header("content-type", "application/jose+json").body(json!({"protected": h, "payload": p, "signature": b64(sig.as_ref())}).to_string()).send().await.map_err(|_| "the certificate authority hung up")?;
            let get = |n: &str| r.headers().get(n).and_then(|h| h.to_str().ok()).map(String::from); self.nonce = get("replay-nonce"); let (place, good) = (get("location"), r.status().is_success()); let t = r.text().await.map_err(|_| "the certificate authority hung up")?; let j: J = serde_json::from_str(&t).unwrap_or(J::Null);
            if good { return Ok((j, place, t)) } if j["type"].as_str().is_some_and(|t| t.ends_with(":badNonce")) { continue } return Err(format!("the certificate authority says: {}", j["detail"].as_str().unwrap_or("no")))
        } Err("the certificate authority does not take our messages".into())
    }
    async fn until(&mut self, url: &str, done: &[&str]) -> Result<J, String> { for i in 0..40u64 { let (j, ..) = self.post(url, None).await?; let s = j["status"].as_str().unwrap_or(""); if done.contains(&s) { return Ok(j) } if s == "invalid" { let why = j["challenges"].as_array().into_iter().flatten().find_map(|c| c["error"]["detail"].as_str()).or(j["error"]["detail"].as_str()).unwrap_or("it was refused"); return Err(why.into()) } tokio::time::sleep(Duration::from_millis(500 + 250 * i.min(14))).await } Err("the certificate authority needs too long".into()) }
    /// The certificate with everything above it, as PEM. The new key is in `key`.
    async fn certificate(&mut self, names: &[String], mail: &str, key: &EcdsaKeyPair) -> Result<String, String> {
        let url = |s: &Acme, k: &str| s.dir[k].as_str().map(String::from).ok_or(format!("the certificate authority has no {k}")); if self.kid.is_none() { let mut a = json!({"termsOfServiceAgreed": true}); if !mail.is_empty() { a["contact"] = json!([format!("mailto:{mail}")]) } let u = url(self, "newAccount")?; self.kid = Some(self.post(&u, Some(&a)).await?.1.ok_or("the certificate authority gave no account")?) }
        let u = url(self, "newOrder")?; let (order, place, _) = self.post(&u, Some(&json!({"identifiers": names.iter().map(|n| json!({"type": "dns", "value": n})).collect::<Vec<_>>()}))).await?; let place = place.ok_or("the certificate authority gave no order")?; let thumb = self.thumb(); let mut mine = vec![];
        let r = async { for a in order["authorizations"].as_array().into_iter().flatten().filter_map(|a| a.as_str()) { let (z, ..) = self.post(a, None).await?; if z["status"] == "valid" { continue } let who = z["identifier"]["value"].as_str().unwrap_or("").to_string(); let c = z["challenges"].as_array().into_iter().flatten().find(|c| c["type"] == "http-01").ok_or("the certificate authority offers no check over port 80")?; let (t, u) = (c["token"].as_str().unwrap_or("").to_string(), c["url"].as_str().unwrap_or("").to_string());
            PROOFS.lock().unwrap().insert(t.clone(), format!("{t}.{thumb}")); mine.push(t); self.post(&u, Some(&json!({}))).await?; self.until(a, &["valid"]).await.map_err(|e| format!("{who}: {e}"))?; }
            let csr = request(key, names)?; self.until(&place, &["ready", "valid"]).await?; self.post(order["finalize"].as_str().unwrap_or(""), Some(&json!({"csr": b64(&csr)}))).await?; let o = self.until(&place, &["valid"]).await?; Ok(self.post(o["certificate"].as_str().ok_or("there is no certificate in the answer")?, None).await?.2) }.await;
        let mut p = PROOFS.lock().unwrap(); for t in mine { p.remove(&t); } r
    }
}

// ---- the door
#[derive(Clone, Debug)] pub struct Place { pub port: u16, pub names: Vec<String> }
/// `{"agreed": true, "mail": "...", "authority": "https://...", "sites": [{"names": ["a.com", "www.a.com"], "port": 8100}]}`
pub struct Plan { mail: String, authority: String, sites: Vec<Place> }
pub fn name_ok(n: &str) -> bool { n.len() < 254 && n.contains('.') && n.split('.').all(|p| !p.is_empty() && p.len() < 64 && !p.starts_with('-') && !p.ends_with('-') && p.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')) && !n.split('.').next_back().unwrap().bytes().all(|c| c.is_ascii_digit()) }
pub fn plan(t: &str) -> Result<Plan, String> {
    let j: J = serde_json::from_str(t).map_err(|e| format!("the list of sites: {e}"))?; if j["agreed"] != true { return Err("the terms of the certificate authority are not accepted".into()) } let mut sites = vec![];
    for s in j["sites"].as_array().into_iter().flatten() { let names: Vec<String> = s["names"].as_array().into_iter().flatten().filter_map(|n| n.as_str().map(String::from)).collect(); if names.is_empty() || !names.iter().all(|n| name_ok(n)) { return Err(format!("`{}` is no list of domains", s["names"])) } sites.push(Place { names, port: s["port"].as_u64().and_then(|p| u16::try_from(p).ok()).filter(|p| *p > 0).ok_or("a site has no port")? }) }
    Ok(Plan { mail: j["mail"].as_str().unwrap_or("").into(), authority: j["authority"].as_str().unwrap_or(LETS_ENCRYPT).into(), sites })
}
#[derive(Debug, Default)] struct Certs(RwLock<HashMap<String, Arc<rustls::sign::CertifiedKey>>>);
impl rustls::server::ResolvesServerCert for Certs { fn resolve(&self, h: rustls::server::ClientHello) -> Option<Arc<rustls::sign::CertifiedKey>> { self.0.read().unwrap().get(&h.server_name()?.to_ascii_lowercase()).cloned() } }
fn pem(t: &str) -> Vec<Vec<u8>> { t.split("-----BEGIN CERTIFICATE-----").skip(1).filter_map(|p| base64::engine::general_purpose::STANDARD.decode(p.split("-----END").next()?.split_whitespace().collect::<String>()).ok()).collect() }
/// Puts a certificate into use and says when it has to be renewed: when two thirds of its time are over.
fn load(certs: &Certs, dir: &Path, p: &Place) -> Option<u64> {
    let f = dir.join(&p.names[0]); let chain = pem(&fs::read_to_string(f.with_file_name(format!("{}.pem", p.names[0]))).ok()?); let key = fs::read(f.with_file_name(format!("{}.key", p.names[0]))).ok()?; let (a, b) = valid(chain.first()?)?; if b <= now() { return None }
    if fs::read_to_string(f.with_file_name(format!("{}.names", p.names[0]))).ok()?.split_whitespace().ne(p.names.iter().map(|n| n.as_str())) { return None } let key = rustls::crypto::ring::sign::any_ecdsa_type(&rustls::pki_types::PrivateKeyDer::Pkcs8(key.into())).ok()?; let c = Arc::new(rustls::sign::CertifiedKey::new(chain.into_iter().map(Into::into).collect(), key)); let mut g = certs.0.write().unwrap(); for n in &p.names { g.insert(n.clone(), c.clone()); } Some(a + (b - a) / 3 * 2)
}
type Body = http_body_util::combinators::BoxBody<hyper::body::Bytes, hyper::Error>;
fn say(status: u16, t: &str) -> hyper::Response<Body> { use http_body_util::BodyExt; hyper::Response::builder().status(status).header("content-type", "text/plain; charset=utf-8").body(http_body_util::Full::new(hyper::body::Bytes::from(t.to_string())).map_err(|e| match e {}).boxed()).unwrap() }
fn host_of<B>(r: &hyper::Request<B>) -> String { let h = r.uri().host().map(String::from).or_else(|| r.headers().get("host")?.to_str().ok().map(String::from)).unwrap_or_default().to_ascii_lowercase(); h.split(':').next().unwrap_or("").trim_end_matches('.').into() }
/// Hands a request to the site. What the visitor says about where the request comes from is thrown away.
async fn hand(mut r: hyper::Request<hyper::body::Incoming>, sites: Arc<HashMap<String, u16>>, from: std::net::IpAddr) -> hyper::Response<Body> {
    use http_body_util::BodyExt; use hyper::header::{self as h, HeaderValue}; let Some(port) = sites.get(&host_of(&r)).copied() else { return say(421, "this name does not live here") }; let up = r.headers().get(h::UPGRADE).cloned(); let mine = up.is_some().then(|| hyper::upgrade::on(&mut r)); if let Some(p) = r.uri().path_and_query().cloned() { let host = host_of(&r); *r.uri_mut() = hyper::Uri::from(p); if let Ok(v) = HeaderValue::from_str(&host) { r.headers_mut().insert(h::HOST, v); } }
    let hs = r.headers_mut(); let gone: Vec<String> = hs.get_all(h::CONNECTION).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(',')).map(|x| x.trim().to_ascii_lowercase()).collect(); for n in gone { if n != "upgrade" && n != "host" { hs.remove(n.as_str()); } } for n in ["connection", "keep-alive", "proxy-connection", "te", "forwarded", "x-forwarded-for", "x-forwarded-proto", "x-forwarded-host", "x-real-ip"] { hs.remove(n); }
    if let Some(u) = &up { hs.insert(h::CONNECTION, HeaderValue::from_static("upgrade")); hs.insert(h::UPGRADE, u.clone()); } hs.insert("x-forwarded-for", HeaderValue::from_str(&from.to_string()).unwrap()); hs.insert("x-forwarded-proto", HeaderValue::from_static("https"));
    let Ok(Ok(s)) = tokio::time::timeout(Duration::from_secs(5), tokio::net::TcpStream::connect(("127.0.0.1", port))).await else { return say(502, "the site does not answer") }; let _ = s.set_nodelay(true); let Ok((mut send, line)) = hyper::client::conn::http1::handshake(hyper_util::rt::TokioIo::new(s)).await else { return say(502, "the site does not answer") }; tokio::spawn(line.with_upgrades());
    let Ok(Ok(mut a)) = tokio::time::timeout(Duration::from_secs(300), send.send_request(r)).await else { return say(502, "the site broke off") };
    if a.status() == 101 { if let Some(mine) = mine { let other = hyper::upgrade::on(&mut a); tokio::spawn(async move { if let (Ok(x), Ok(y)) = (mine.await, other.await) { let _ = tokio::io::copy_bidirectional(&mut hyper_util::rt::TokioIo::new(x), &mut hyper_util::rt::TokioIo::new(y)).await; } }); } } else { for n in ["connection", "keep-alive"] { a.headers_mut().remove(n); } } a.map(|b| b.boxed())
}
/// Port 80: proofs for the authority, and the way to https.
fn plain(r: &hyper::Request<hyper::body::Incoming>, sites: &HashMap<String, u16>, certs: &Certs) -> hyper::Response<Body> {
    if let Some(t) = r.uri().path().strip_prefix("/.well-known/acme-challenge/") { return match PROOFS.lock().unwrap().get(t) { Some(p) => say(200, p), None => say(404, "no") } } let host = host_of(r); if !sites.contains_key(&host) { return say(421, "this name does not live here") } if !certs.0.read().unwrap().contains_key(&host) { return say(503, "the certificate is being made; try again in a minute") }
    let mut a = say(308, "https"); if let Ok(v) = format!("https://{host}{}", r.uri().path_and_query().map_or("/", |p| p.as_str())).parse() { a.headers_mut().insert("location", v); } a
}
fn note(m: &str) { eprintln!("{m}") }
pub fn main(list: PathBuf, dir: PathBuf, low: u16, high: u16) -> Result<(), String> {
    let _ = rustls::crypto::ring::default_provider().install_default(); // whoever came first with one is right too
    let p = plan(&fs::read_to_string(&list).map_err(|e| format!("{}: {e}", list.display()))?)?; let certs = Arc::new(Certs::default()); let sites: Arc<HashMap<String, u16>> = Arc::new(p.sites.iter().flat_map(|s| s.names.iter().map(|n| (n.clone(), s.port))).collect());
    let mut tls = rustls::ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider())).with_safe_default_protocol_versions().map_err(|e| e.to_string())?.with_no_client_auth().with_cert_resolver(certs.clone()); tls.alpn_protocols = vec![b"http/1.1".to_vec()]; let tls = tokio_rustls::TlsAcceptor::from(Arc::new(tls));
    RT.block_on(async move {
        // on Linux `::` also takes visitors with old addresses, on Windows it does not
        let bind = |p: u16| async move { match tokio::net::TcpListener::bind((if cfg!(windows) { "0.0.0.0" } else { "::" }, p)).await { Ok(l) => Ok(l), Err(_) => tokio::net::TcpListener::bind(("0.0.0.0", p)).await.map_err(|e| format!("port {p}: {e}")) } }; let (l80, l443) = (bind(low).await?, bind(high).await?); let room = Arc::new(tokio::sync::Semaphore::new(8192)); note(&format!("the door is open on {low} and {high} for {} name(s)", sites.len()));
        let build = || { let mut b = hyper::server::conn::http1::Builder::new(); b.timer(hyper_util::rt::TokioTimer::new()).header_read_timeout(Duration::from_secs(20)).max_buf_size(64 << 10); b };
        let (c, s, m) = (certs.clone(), sites.clone(), room.clone()); tokio::spawn(async move { loop { let Ok(pass) = m.clone().acquire_owned().await else { return }; let Ok((t, _)) = l80.accept().await else { tokio::time::sleep(Duration::from_millis(50)).await; continue }; let (c, s) = (c.clone(), s.clone()); let b = build(); tokio::spawn(async move { let _pass = pass; let _ = b.serve_connection(hyper_util::rt::TokioIo::new(t), hyper::service::service_fn(move |r| { let a = plain(&r, &s, &c); async move { Ok::<_, std::convert::Infallible>(a) } })).await; }); } });
        let c = certs.clone(); let renew = async move { let mut wait: HashMap<String, (u64, u64)> = HashMap::new(); loop { let mut acme: Option<Acme> = None; for s in &p.sites { let n = &s.names[0]; if load(&c, &dir, s).is_some_and(|t| t > now()) { continue } let (next, times) = wait.get(n).copied().unwrap_or((0, 0)); if next > now() { continue }
            let r = async { if acme.is_none() { acme = Some(Acme::start(&p.authority, &new_key(&dir.join("account.key"))?).await?) } let k = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &SystemRandom::new()).map_err(|_| "cannot make a key")?; let pair = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, k.as_ref(), &SystemRandom::new()).map_err(|_| "cannot make a key")?; let t = acme.as_mut().unwrap().certificate(&s.names, &p.mail, &pair).await?; if pem(&t).is_empty() { return Err("the certificate is empty".to_string()) }
                keep(&dir.join(format!("{n}.key")), k.as_ref())?; keep(&dir.join(format!("{n}.names")), s.names.join(" ").as_bytes())?; keep(&dir.join(format!("{n}.pem")), t.as_bytes())?; load(&c, &dir, s).ok_or("the new certificate does not work")?; Ok(()) }.await;
            match r { Ok(()) => { wait.remove(n); note(&format!("{n}: certificate ready")) } Err::<(), String>(e) => { let pause = (300u64 << times.min(6)).min(6 * 3600); wait.insert(n.clone(), (now() + pause, times + 1)); note(&format!("{n}: {e}; the next try is in {} minutes", pause / 60)) } } } tokio::time::sleep(Duration::from_secs(60)).await } }; tokio::spawn(renew);
        loop { let Ok(pass) = room.clone().acquire_owned().await else { return Ok(()) }; let Ok((t, from)) = l443.accept().await else { tokio::time::sleep(Duration::from_millis(50)).await; continue }; let _ = t.set_nodelay(true); let (tls, s) = (tls.clone(), sites.clone()); let b = build(); tokio::spawn(async move { let _pass = pass; let Ok(Ok(t)) = tokio::time::timeout(Duration::from_secs(10), tls.accept(t)).await else { return }; let ip = from.ip().to_canonical(); let _ = b.serve_connection(hyper_util::rt::TokioIo::new(t), hyper::service::service_fn(move |r| { let s = s.clone(); async move { Ok::<_, std::convert::Infallible>(hand(r, s, ip).await) } })).with_upgrades().await; }); }
    })
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn names() { for good in ["a.com", "www.xn--mgbai9azgqp6j.ir", "a-b.c9.org"] { assert!(name_ok(good), "{good}") } for bad in ["", "localhost", "a..com", "-a.com", "a.com-", "A.com", "a b.com", "1.2.3.4", "a.com/x", "*.a.com"] { assert!(!name_ok(bad), "{bad}") } }
    #[test] fn a_plan_needs_consent() { assert!(plan(r#"{"sites": []}"#).is_err()); assert!(plan(r#"{"agreed": true, "sites": [{"names": ["../x"], "port": 1}]}"#).is_err()); assert!(plan(r#"{"agreed": true, "sites": [{"names": ["a.com"], "port": 8100}]}"#).is_ok()) }
    #[test] fn a_request_is_well_formed() { let k = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &SystemRandom::new()).unwrap(); let k = EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, k.as_ref(), &SystemRandom::new()).unwrap(); let r = request(&k, &["a.com".into(), "b.a.com".into()]).unwrap(); let (t, inside, rest) = open(&r).unwrap(); assert!(t == 0x30 && rest.is_empty()); let (_, body, more) = open(inside).unwrap(); let n = inside.len() - more.len(); let (_, _, sig) = open(more).unwrap(); let (_, sig, _) = open(sig).unwrap(); ring::signature::UnparsedPublicKey::new(&ring::signature::ECDSA_P256_SHA256_ASN1, k.public_key().as_ref()).verify(&inside[..n], &sig[1..]).unwrap(); assert!(body.windows(7).any(|w| w == b"b.a.com")); for i in 0..r.len() { let _ = valid(&r[i..]); } }
}
