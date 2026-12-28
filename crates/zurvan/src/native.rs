//! Built-in helpers behind the libraries: hashes, patterns, bytes, processes, compression.
use crate::rt::*;
use base64::Engine as _;
use hmac::{KeyInit, Mac};
use sha2::Digest;
use std::{collections::HashMap, io::{Read, Write}, cell::RefCell};
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const B64U: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn b64(b: &[u8]) -> String { B64.encode(b) }
pub fn unb64(s: &str) -> Option<Vec<u8>> { let s: String = s.chars().filter(|c| !c.is_whitespace()).collect(); let t = s.trim_end_matches('='); base64::engine::general_purpose::STANDARD_NO_PAD.decode(t).or_else(|_| B64U.decode(t)).ok() }
fn b(v: u64) -> &'static [u8] { raw(fields(v)[0]) }
fn give(c: &mut Ctx, v: Vec<u8>) -> u64 { let s = c.bytes(&v); c.rec(0, 1, &[s]) }
fn re(p: &str) -> Result<regex::Regex, String> { thread_local! { static R: RefCell<HashMap<String, regex::Regex>> = RefCell::new(HashMap::new()); } R.with(|r| { let mut r = r.borrow_mut(); if let Some(x) = r.get(p) { return Ok(x.clone()) } if r.len() > 200 { r.clear() } let x = regex::RegexBuilder::new(p).size_limit(4 << 20).build().map_err(|e| format!("bad pattern: {}", e.to_string().lines().last().unwrap_or("")))?; r.insert(p.into(), x.clone()); Ok(x) }) }
/// A new random number for every message stands in front of the hidden data.
fn seal(d: &[u8], key: &[u8]) -> Result<Vec<u8>, String> { use ring::aead::*; let k = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|_| "Secret: the key must be 32 bytes")?); let mut n = [0u8; NONCE_LEN]; getrandom::fill(&mut n).map_err(|_| "no random numbers from the system")?; let mut v = d.to_vec(); k.seal_in_place_append_tag(Nonce::assume_unique_for_key(n), Aad::empty(), &mut v).map_err(|_| "Secret: too much data")?; Ok([&n[..], &v].concat()) }
fn unseal(d: &[u8], key: &[u8]) -> Result<Vec<u8>, String> { use ring::aead::*; let k = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|_| "Secret: the key must be 32 bytes")?); if d.len() < NONCE_LEN { return Err("this was not closed with this key".into()) } let (n, v) = d.split_at(NONCE_LEN); let mut v = v.to_vec(); let n = k.open_in_place(Nonce::try_assume_unique_for_key(n).unwrap(), Aad::empty(), &mut v).map_err(|_| "this was not closed with this key, or it was changed")?.len(); v.truncate(n); Ok(v) }
macro_rules! rx { ($c:ident, $p:expr, $r:ident => $e:expr) => { match re(text($p)) { Ok($r) => $e, Err(m) => $c.fail(m) } } }
fn found(c: &mut Ctx, m: Option<regex::Captures>, all: &str) -> Option<u64> { let m = m?; let w = m.get(0).unwrap(); let at = all[..w.start()].chars().count() as u64; let t = c.str(w.as_str()); let g = m.iter().skip(1).map(|x| c.str(x.map_or("", |x| x.as_str()))).collect(); let g = c.list(true, g); Some(c.rec(0, 0b101, &[t, at, g])) }
pub const TABLE: &[(&str, F)] = &[
    ("Bytes.len", |_, a| b(a[0]).len() as u64), ("Bytes.of", |c, a| give(c, raw(a[0]).to_vec())), ("Bytes.text", |c, a| match std::str::from_utf8(b(a[0])) { Ok(s) => { let s = c.str(s); c.some(s, true) } Err(_) => 1 }),
    ("Bytes.base64", |c, a| c.str(&B64.encode(b(a[0])))), ("Bytes.base64_url", |c, a| c.str(&B64U.encode(b(a[0])))), ("Bytes.hex", |c, a| c.str(&hex(b(a[0])))), ("Bytes.from_base64", |c, a| match unb64(text(a[0])) { Some(v) => { let v = give(c, v); c.some(v, true) } None => 1 }),
    ("Bytes.random", |c, a| { let mut v = vec![0; (a[0] as i64).clamp(0, 1 << 24) as usize]; if getrandom::fill(&mut v).is_err() { return c.fail("no random numbers from the system") } give(c, v) }), ("Bytes.slice", |c, a| { let s = b(a[0]); let n = s.len() as i64; let (x, y) = ((a[1] as i64).clamp(0, n), (a[2] as i64).clamp(0, n)); give(c, s[x as usize..y.max(x) as usize].to_vec()) }), ("Bytes.concat", |c, a| give(c, [b(a[0]), b(a[1])].concat())),
    ("Bytes.list", |c, a| { c.h.list_raw(zurvan_core::ek::U8, false, b(a[0])) }), ("Bytes.from_list", |c, a| { let s = c.bytes(raw(a[0])); c.rec(0, 1, &[s]) }),
    ("Bytes.find", |c, a| { let (s, p) = (b(a[0]), b(a[1])); let from = (a[2] as i64).max(0) as usize; if p.is_empty() || from > s.len() { return 1 } let first = p[0]; let mut i = from; while i + p.len() <= s.len() { match s[i..=s.len() - p.len()].iter().position(|x| *x == first) { None => return 1, Some(k) => { i += k; if s[i..i + p.len()] == *p { return c.some(i as u64, false) } i += 1 } } } 1 }),
    ("Bytes.gzip", |c, a| { let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); let _ = e.write_all(b(a[0])); give(c, e.finish().unwrap_or_default()) }),
    ("Bytes.gunzip", |c, a| { let mut o = vec![]; let r = flate2::read::GzDecoder::new(b(a[0])).take(1 << 30).read_to_end(&mut o); let r = r.map(|_| o).map_err(|_| "not gzip data".to_string()); c.res(r, |c, o| (give(c, o), true)) }),
    ("Bytes.deflate", |c, a| { let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default()); let _ = e.write_all(b(a[0])); give(c, e.finish().unwrap_or_default()) }),
    ("Bytes.inflate", |c, a| { let max = (a[1] as i64).max(0) as u64; let mut o = vec![]; let r = flate2::read::DeflateDecoder::new(b(a[0])).take(max.saturating_add(1)).read_to_end(&mut o); let r = match r { Err(_) => Err("the packed data is damaged".to_string()), Ok(_) if o.len() as u64 > max => Err(format!("the data is larger than {max} bytes")), _ => Ok(o) }; c.res(r, |c, o| (give(c, o), true)) }),
    ("Hash.crc32", |_, a| { let mut h = flate2::Crc::new(); h.update(b(a[0])); h.sum() as u64 }),
    ("Secret.close", |c, a| match seal(b(a[0]), b(a[1])) { Ok(v) => give(c, v), Err(m) => c.fail(m) }), ("Secret.open", |c, a| { let r = unseal(b(a[0]), b(a[1])); c.res(r, |c, v| (give(c, v), true)) }),
    ("Hash.sha256", |c, a| c.str(&hex(&sha2::Sha256::digest(b(a[0]))))), ("Hash.sha512", |c, a| c.str(&hex(&sha2::Sha512::digest(b(a[0]))))), ("Hash.md5", |c, a| c.str(&hex(&md5::Md5::digest(b(a[0]))))),
    ("Hash.hmac_sha256", |c, a| { let mut m = hmac::Hmac::<sha2::Sha256>::new_from_slice(b(a[0])).expect("any key length"); m.update(b(a[1])); let v = m.finalize().into_bytes().to_vec(); give(c, v) }),
    ("Hash.same", |_, a| { let (x, y) = (raw(a[0]), raw(a[1])); (x.len() == y.len() && x.iter().zip(y).fold(0, |d, (p, q)| d | (p ^ q)) == 0) as u64 }),
    ("Password.hash", |c, a| { use argon2::password_hash::PasswordHasher; match argon2::Argon2::default().hash_password(raw(a[0])) { Ok(h) => c.str(&h.to_string()), Err(_) => c.fail("the password could not be hashed") } }),
    ("Password.check", |_, a| { use argon2::password_hash::PasswordVerifier; argon2::PasswordHash::new(text(a[1])).is_ok_and(|h| argon2::Argon2::default().verify_password(raw(a[0]), &h).is_ok()) as u64 }),
    ("Regex.test", |c, a| rx!(c, a[0], r => r.is_match(text(a[1])) as u64)), ("Regex.replace", |c, a| rx!(c, a[0], r => { let s = r.replace_all(text(a[1]), text(a[2])).into_owned(); c.str(&s) })), ("Regex.split", |c, a| rx!(c, a[0], r => { let l = r.split(text(a[1])).map(|s| c.str(s)).collect(); c.list(true, l) })),
    ("Regex.first", |c, a| rx!(c, a[0], r => { let t = text(a[1]); match found(c, r.captures(t), t) { Some(v) => c.some(v, true), None => 1 } })), ("Regex.all", |c, a| rx!(c, a[0], r => { let t = text(a[1]); let l = r.captures_iter(t).filter_map(|m| found(c, Some(m), t)).collect(); c.list(true, l) })),
    ("Url.encode", |c, a| { let s = raw(a[0]).iter().map(|x| if x.is_ascii_alphanumeric() || b"-_.~".contains(x) { (*x as char).to_string() } else { format!("%{x:02X}") }).collect::<String>(); c.str(&s) }), ("Url.decode", |c, a| { let s = crate::svc::decode(text(a[0]), true); c.str(&s) }),
    ("Process.run", |c, a| { c.flush(); let p = text(a[0]); let r = std::process::Command::new(p).args(items(a[1]).iter().map(|x| text(*x))).stdin(std::process::Stdio::null()).output().map_err(|e| format!("{p}: {}", if e.kind() == std::io::ErrorKind::NotFound { "program not found".into() } else { e.to_string() })); c.res(r, |c, o| { let (x, y) = (c.str(&String::from_utf8_lossy(&o.stdout).into_owned()), c.str(&String::from_utf8_lossy(&o.stderr).into_owned())); (c.rec(0, 0b110, &[o.status.code().unwrap_or(-1) as i64 as u64, x, y]), true) }) }),
    ("Fs.read_bytes", |c, a| { let p = text(a[0]); let r = io(std::fs::read(p), p); c.res(r, |c, v| (give(c, v), true)) }), ("Fs.write_bytes", |c, a| { let p = text(a[0]); let r = io(std::fs::write(p, b(a[1])), p); c.res(r, |_, _| (0, false)) }),
    ("Fs.size", |c, a| { let p = text(a[0]); let r = io(std::fs::metadata(p), p); c.res(r, |_, m| (m.len(), false)) }),
    ("f64.fixed", |c, a| { let s = format!("{:.*}", (a[1] as i64).clamp(0, 30) as usize, f64::from_bits(a[0])); c.str(&s) }), ("f64.atan2", |_, a| f64::from_bits(a[0]).atan2(f64::from_bits(a[1])).to_bits()), ("f64.log10", |_, a| f64::from_bits(a[0]).log10().to_bits()),
    ("log_", |c, a| { c.flush(); crate::cgi::log(text(a[0])); 0 }),
];
