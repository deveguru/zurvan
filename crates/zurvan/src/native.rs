//! Built-in helpers behind the libraries: hashes, patterns, bytes, processes, compression.
use crate::rt::*;
use base64::Engine as _;
use hmac::{KeyInit, Mac};
use sha2::Digest;
#[cfg(feature = "patterns")] use std::{cell::RefCell, collections::HashMap};
use std::io::{Read, Write};
const B64: base64::engine::GeneralPurpose = base64::engine::general_purpose::STANDARD;
const B64U: base64::engine::GeneralPurpose = base64::engine::general_purpose::URL_SAFE_NO_PAD;
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn b64(b: &[u8]) -> String { B64.encode(b) }
pub fn unb64(s: &str) -> Option<Vec<u8>> { let s: String = s.chars().filter(|c| !c.is_whitespace()).collect(); let t = s.trim_end_matches('='); base64::engine::general_purpose::STANDARD_NO_PAD.decode(t).or_else(|_| B64U.decode(t)).ok() }
pub fn decode(s: &str, plus: bool) -> String { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { match b[i] { b'%' if i + 2 < b.len() && s.is_char_boundary(i + 1) && s.is_char_boundary(i + 3) && u8::from_str_radix(&s[i + 1..i + 3], 16).is_ok() => { o.push(u8::from_str_radix(&s[i + 1..i + 3], 16).unwrap()); i += 2 } b'+' if plus => o.push(b' '), x => o.push(x) } i += 1 } String::from_utf8_lossy(&o).into_owned() }
fn b(v: u64) -> &'static [u8] { raw(fields(v)[0]) }
pub fn raw_bytes(v: u64) -> Vec<u8> { b(v).to_vec() }
pub fn give(c: &mut Ctx, v: Vec<u8>) -> u64 { let s = c.bytes(&v); c.rec(0, 1, &[s]) }
#[cfg(feature = "patterns")] fn re(p: &str) -> Result<regex::Regex, String> { thread_local! { static R: RefCell<HashMap<String, regex::Regex>> = RefCell::new(HashMap::new()); } R.with(|r| { let mut r = r.borrow_mut(); if let Some(x) = r.get(p) { return Ok(x.clone()) } if r.len() > 200 { r.clear() } let x = regex::RegexBuilder::new(p).size_limit(4 << 20).build().map_err(|e| format!("bad pattern: {}", e.to_string().lines().last().unwrap_or("")))?; r.insert(p.into(), x.clone()); Ok(x) }) }
/// A new random number for every message stands in front of the hidden data.
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] fn seal(d: &[u8], key: &[u8]) -> Result<Vec<u8>, String> { use ring::aead::*; let k = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|_| "Secret: the key must be 32 bytes")?); let mut n = [0u8; NONCE_LEN]; if !crate::host::random(&mut n) { return Err("no random numbers from the system".into()) }; let mut v = d.to_vec(); k.seal_in_place_append_tag(Nonce::assume_unique_for_key(n), Aad::empty(), &mut v).map_err(|_| "Secret: too much data")?; Ok([&n[..], &v].concat()) }
#[cfg(all(feature = "full", not(target_arch = "wasm32")))] fn unseal(d: &[u8], key: &[u8]) -> Result<Vec<u8>, String> { use ring::aead::*; let k = LessSafeKey::new(UnboundKey::new(&AES_256_GCM, key).map_err(|_| "Secret: the key must be 32 bytes")?); if d.len() < NONCE_LEN { return Err("this was not closed with this key".into()) } let (n, v) = d.split_at(NONCE_LEN); let mut v = v.to_vec(); let n = k.open_in_place(Nonce::try_assume_unique_for_key(n).unwrap(), Aad::empty(), &mut v).map_err(|_| "this was not closed with this key, or it was changed")?.len(); v.truncate(n); Ok(v) }
#[cfg(not(target_arch = "wasm32"))] use crate::cgi::log; #[cfg(target_arch = "wasm32")] use crate::web::log;
#[cfg(feature = "patterns")] macro_rules! rx { ($c:ident, $p:expr, $r:ident => $e:expr) => { match re(text($p)) { Ok($r) => $e, Err(m) => $c.fail(m) } } }
#[cfg(feature = "patterns")] fn found(c: &mut Ctx, m: Option<regex::Captures>, all: &str) -> Option<u64> { let m = m?; let w = m.get(0).unwrap(); let at = all[..w.start()].chars().count() as u64; let t = c.str(w.as_str()); let g = m.iter().skip(1).map(|x| c.str(x.map_or("", |x| x.as_str()))).collect(); let g = c.list(true, g); Some(c.rec(0, 0b101, &[t, at, g])) }
fn paths(c: &mut Ctx, p: Vec<(String, String)>) -> u64 { let m = c.h.map(true, true, 0); for (k, v) in p { let s = c.str(&v); if let Some(o) = c.h.map_put_with(m, Key::S(k.as_bytes()), s, |h| h.str(&k)) { c.release(o) } } m }
static METRICS: std::sync::Mutex<std::collections::BTreeMap<String, f64>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
pub const TABLE: &[(&str, F)] = &[
    // names come from the program, but labels may come from visitors: the list has an end
    ("metric_", |_, a| { let mut g = METRICS.lock().unwrap(); if g.len() < 20_000 || g.contains_key(text(a[0])) { let v = g.entry(text(a[0]).into()).or_insert(0.0); let x = f64::from_bits(a[1]); if a[2] != 0 { *v = x } else { *v += x } } 0 }),
    ("metrics_", |c, _| { let s: String = METRICS.lock().unwrap().iter().map(|(k, v)| format!("{k} {v}\n")).collect(); c.str(&s) }),
    ("path_match_", |c, a| { let (p, q) = (text(a[0]), text(a[1])); let (p, q): (Vec<_>, Vec<_>) = (p.trim_matches('/').split('/').collect(), q.trim_matches('/').split('/').collect()); let mut m = vec![]; let rest = p.last().is_some_and(|x| x.ends_with("...}")); if if rest { q.len() < p.len() } else { p.len() != q.len() } { return 1 } if rest { let n = p.len() - 1; if q[n..].iter().all(|x| x.is_empty()) { return 1 } m.push((p[n][1..p[n].len() - 4].to_string(), q[n..].join("/"))) } for (x, y) in p.iter().take(p.len() - rest as usize).zip(q) { if let Some(n) = x.strip_prefix('{').and_then(|x| x.strip_suffix('}')) { if y.is_empty() { return 1 } m.push((n.to_string(), y.to_string())) } else if *x != y { return 1 } } let m = paths(c, m); c.some(m, true) }),
    ("Bytes.len", |_, a| b(a[0]).len() as u64), ("Bytes.of", |c, a| give(c, raw(a[0]).to_vec())), ("Bytes.text", |c, a| match std::str::from_utf8(b(a[0])) { Ok(s) => { let s = c.str(s); c.some(s, true) } Err(_) => 1 }),
    ("Bytes.base64", |c, a| c.str(&B64.encode(b(a[0])))), ("Bytes.base64_url", |c, a| c.str(&B64U.encode(b(a[0])))), ("Bytes.hex", |c, a| c.str(&hex(b(a[0])))), ("Bytes.from_base64", |c, a| match unb64(text(a[0])) { Some(v) => { let v = give(c, v); c.some(v, true) } None => 1 }),
    ("Bytes.random", |c, a| { let mut v = vec![0; (a[0] as i64).clamp(0, 1 << 24) as usize]; if !crate::host::random(&mut v) { return c.fail("no random numbers from the system") } give(c, v) }), ("Bytes.slice", |c, a| { let s = b(a[0]); let n = s.len() as i64; let (x, y) = ((a[1] as i64).clamp(0, n), (a[2] as i64).clamp(0, n)); give(c, s[x as usize..y.max(x) as usize].to_vec()) }), ("Bytes.concat", |c, a| give(c, [b(a[0]), b(a[1])].concat())),
    ("Bytes.list", |c, a| { c.h.list_raw(zurvan_core::ek::U8, false, b(a[0])) }), ("Bytes.from_list", |c, a| { let s = c.bytes(raw(a[0])); c.rec(0, 1, &[s]) }),
    ("Bytes.find", |c, a| { let (s, p) = (b(a[0]), b(a[1])); let from = (a[2] as i64).max(0) as usize; if p.is_empty() || from > s.len() { return 1 } let first = p[0]; let mut i = from; while i + p.len() <= s.len() { match s[i..=s.len() - p.len()].iter().position(|x| *x == first) { None => return 1, Some(k) => { i += k; if s[i..i + p.len()] == *p { return c.some(i as u64, false) } i += 1 } } } 1 }),
    ("Bytes.gzip", |c, a| { let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); let _ = e.write_all(b(a[0])); give(c, e.finish().unwrap_or_default()) }),
    ("Bytes.gunzip", |c, a| { let mut o = vec![]; let r = flate2::read::MultiGzDecoder::new(b(a[0])).take(1 << 30).read_to_end(&mut o); let r = r.map(|_| o).map_err(|_| "not gzip data".to_string()); c.res(r, |c, o| (give(c, o), true)) }),
    ("Bytes.deflate", |c, a| { let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default()); let _ = e.write_all(b(a[0])); give(c, e.finish().unwrap_or_default()) }),
    ("Bytes.inflate", |c, a| { let max = (a[1] as i64).max(0) as u64; let mut o = vec![]; let r = flate2::read::DeflateDecoder::new(b(a[0])).take(max.saturating_add(1)).read_to_end(&mut o); let r = match r { Err(_) => Err("the packed data is damaged".to_string()), Ok(_) if o.len() as u64 > max => Err(format!("the data is larger than {max} bytes")), _ => Ok(o) }; c.res(r, |c, o| (give(c, o), true)) }),
    ("Zone.tzdata", |c, a| c.str(tzdata(text(a[0])))),
    ("SentencePiece.model_", |c, a| { let r = crate::spm::model(b(a[0])); c.res(r, |c, s| (c.str(&s), true)) }),
    ("SentencePiece.normalize_", |c, a| { let users: Vec<&str> = items(a[1]).iter().map(|&s| text(s)).collect(); let f = a[3]; let s = crate::spm::normalize(b(a[0]), &users, text(a[2]), f & 1 != 0, f & 2 != 0, f & 4 != 0, f & 8 != 0); c.str(&s) }),
    ("Parquet.info_", |c, a| { let r = crate::parquet::open(b(a[0])).map(|f| serde_json::json!({"rows": f.rows, "columns": f.cols.iter().map(|c| serde_json::json!({"name": c.name, "kind": c.kind, "optional": c.optional, "nested": c.nested})).collect::<Vec<_>>()}).to_string()); c.res(r, |c, s| (c.str(&s), true)) }),
    ("Parquet.cells_", |c, a| { let d = b(a[0]); let r = crate::parquet::open(d).and_then(|f| crate::parquet::column(d, &f, a[1] as usize)); c.res(r, |c, (v, m)| (pq_cells(c, v, &m), true)) }),
    ("Parquet.write_", |c, a| { let r = pq_write(&a[..9]); c.res(r, |c, v| (give(c, v), true)) }),
    ("Tensor.matmul_", |c, a| { let (x, y) = (fl(a[0]), fl(a[1])); let u = |i: usize| a[i] as usize; floats(c, crate::tensor::matmul(&x, &y, u(2), u(3), u(4), u(5), u(6), u(7))) }),
    ("Tensor.matmul_gpu_", |c, a| { let (x, y) = (fl(a[0]), fl(a[1])); let u = |i: usize| a[i] as usize; let r = crate::gpu::matmul(&x, &y, u(2), u(3), u(4), u(5), u(6), u(7)); c.res(r, |c, v| (floats(c, v), true)) }),
    ("Gpu.name_", |c, _| { let r = crate::gpu::card().map(|k| format!("{}\t{}", k.name, k.memory)); c.res(r, |c, s| (c.str(&s), true)) }),
    ("Tensor.zip_", |c, a| floats(c, crate::tensor::zip(a[0] as i64, &fl(a[1]), &ints(a[2]), &fl(a[3]), &ints(a[4]), &ints(a[5])))),
    ("Tensor.each_", |c, a| floats(c, crate::tensor::each(a[0] as i64, &fl(a[1]), f64::from_bits(a[2])))),
    ("Tensor.fold_", |c, a| floats(c, crate::tensor::fold(a[0] as i64, &fl(a[1]), &ints(a[2]), a[3] as usize))),
    ("Tensor.down_", |c, a| floats(c, crate::tensor::down(&fl(a[0]), &ints(a[1]), &ints(a[2])))),
    ("Tensor.permute_", |c, a| floats(c, crate::tensor::permute(&fl(a[0]), &ints(a[1]), &ints(a[2])))),
    ("Hash.crc32", |_, a| { let mut h = flate2::Crc::new(); h.update(b(a[0])); h.sum() as u64 }),
    #[cfg(all(feature = "full", not(target_arch = "wasm32")))] ("Secret.close", |c, a| match seal(b(a[0]), b(a[1])) { Ok(v) => give(c, v), Err(m) => c.fail(m) }), 
    #[cfg(all(feature = "full", not(target_arch = "wasm32")))] ("Secret.open", |c, a| { let r = unseal(b(a[0]), b(a[1])); c.res(r, |c, v| (give(c, v), true)) }),
    ("Hash.sha256", |c, a| c.str(&hex(&sha2::Sha256::digest(b(a[0]))))), ("Hash.sha512", |c, a| c.str(&hex(&sha2::Sha512::digest(b(a[0]))))), ("Hash.md5", |c, a| c.str(&hex(&md5::Md5::digest(b(a[0]))))),
    ("Hash.hmac_sha256", |c, a| { let mut m = hmac::Hmac::<sha2::Sha256>::new_from_slice(b(a[0])).expect("any key length"); m.update(b(a[1])); let v = m.finalize().into_bytes().to_vec(); give(c, v) }),
    ("Hash.same", |_, a| { let (x, y) = (raw(a[0]), raw(a[1])); (x.len() == y.len() && x.iter().zip(y).fold(0, |d, (p, q)| d | (p ^ q)) == 0) as u64 }),
    #[cfg(all(feature = "full", not(target_arch = "wasm32")))] ("Password.hash", |c, a| { use argon2::password_hash::PasswordHasher; match argon2::Argon2::default().hash_password(raw(a[0])) { Ok(h) => c.str(&h.to_string()), Err(_) => c.fail("the password could not be hashed") } }),
    #[cfg(all(feature = "full", not(target_arch = "wasm32")))] ("Password.check", |_, a| { use argon2::password_hash::PasswordVerifier; argon2::PasswordHash::new(text(a[1])).is_ok_and(|h| argon2::Argon2::default().verify_password(raw(a[0]), &h).is_ok()) as u64 }),
    #[cfg(feature = "patterns")] ("Regex.test", |c, a| rx!(c, a[0], r => r.is_match(text(a[1])) as u64)), #[cfg(feature = "patterns")] ("Regex.replace", |c, a| rx!(c, a[0], r => { let s = r.replace_all(text(a[1]), text(a[2])).into_owned(); c.str(&s) })), #[cfg(feature = "patterns")] ("Regex.split", |c, a| rx!(c, a[0], r => { let l = r.split(text(a[1])).map(|s| c.str(s)).collect(); c.list(true, l) })),
    #[cfg(feature = "patterns")] ("Regex.first", |c, a| rx!(c, a[0], r => { let t = text(a[1]); match found(c, r.captures(t), t) { Some(v) => c.some(v, true), None => 1 } })), #[cfg(feature = "patterns")] ("Regex.all", |c, a| rx!(c, a[0], r => { let t = text(a[1]); let l = r.captures_iter(t).filter_map(|m| found(c, Some(m), t)).collect(); c.list(true, l) })),
    ("Url.encode", |c, a| { let s = raw(a[0]).iter().map(|x| if x.is_ascii_alphanumeric() || b"-_.~".contains(x) { (*x as char).to_string() } else { format!("%{x:02X}") }).collect::<String>(); c.str(&s) }), ("Url.decode", |c, a| { let s = decode(text(a[0]), true); c.str(&s) }),
    #[cfg(not(target_arch = "wasm32"))] ("Process.run", |c, a| { let p = crate::engine::program(text(a[0])); let v: Vec<String> = items(a[1]).iter().map(|x| text(*x).to_string()).collect(); c.away(move || std::process::Command::new(&p).args(v).stdin(std::process::Stdio::null()).output().map_err(|e| format!("{p}: {}", if e.kind() == std::io::ErrorKind::NotFound { "program not found".into() } else { e.to_string() })), |c, r| c.res(r, |c, o| { let (x, y) = (c.str(&String::from_utf8_lossy(&o.stdout).into_owned()), c.str(&String::from_utf8_lossy(&o.stderr).into_owned())); (c.rec(0, 0b110, &[o.status.code().unwrap_or(-1) as i64 as u64, x, y]), true) })) }),
    ("Fs.read_bytes", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::read(p), p); c.res(r, |c, v| (give(c, v), true)) }), ("Fs.write_bytes", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::write(p, b(a[1])), p); c.res(r, |_, _| (0, false)) }),
    ("Fs.size", |c, a| { let p = text(a[0]); if let Err(e) = c.file_ok(p) { return c.bad(e) } let r = io(std::fs::metadata(p), p); c.res(r, |_, m| (m.len(), false)) }),
    ("f64.fixed", |c, a| { let s = format!("{:.*}", (a[1] as i64).clamp(0, 30) as usize, f64::from_bits(a[0])); c.str(&s) }), ("f64.atan2", |_, a| f64::from_bits(a[0]).atan2(f64::from_bits(a[1])).to_bits()), ("f64.log10", |_, a| f64::from_bits(a[0]).log10().to_bits()),
    ("log_", |c, a| { c.flush(); log(text(a[0])); 0 }),
];

/// The cells of a column as a record of five lists, of which one is filled (by the kind; texts and bytes both for a column of bytes), and which rows are missing.
fn pq_cells(c: &mut Ctx, v: crate::parquet::Vals, missing: &[bool]) -> u64 {
    use crate::parquet::Vals; let e = |c: &mut Ctx| c.h.list(zurvan_core::ek::W8, false, 0); let es = |c: &mut Ctx| c.h.list(zurvan_core::ek::W8, true, 0);
    let (i, f, t, bo, bl) = match v {
        Vals::I(x) => { let l = c.h.list_raw(zurvan_core::ek::W8, false, unsafe { std::slice::from_raw_parts(x.as_ptr() as *const u8, x.len() * 8) }); (l, e(c), es(c), e(c), es(c)) }
        Vals::F(x) => { let l = floats(c, x); (e(c), l, es(c), e(c), es(c)) }
        Vals::B(x) => { let l = c.h.list_of(zurvan_core::ek::W8, false, &x.iter().map(|&b| b as u64).collect::<Vec<_>>()); (e(c), e(c), es(c), l, es(c)) }
        Vals::S(x) => { let ts: Vec<u64> = x.iter().map(|s| c.h.str(&String::from_utf8_lossy(s))).collect(); let tl = c.h.list_of(zurvan_core::ek::W8, true, &ts); let bs: Vec<u64> = x.into_iter().map(|s| give(c, s)).collect(); let bl = c.h.list_of(zurvan_core::ek::W8, true, &bs); (e(c), e(c), tl, e(c), bl) }
    };
    let m = c.h.list_of(zurvan_core::ek::W8, false, &missing.iter().map(|&b| b as u64).collect::<Vec<_>>());
    c.rec(0, 0b111111, &[i, f, t, bo, bl, m])
}
fn pq_write(a: &[u64]) -> Result<Vec<u8>, String> {
    use crate::parquet::{Out, Vals}; let names = items(a[0]); let kinds = items(a[1]); let mut cols = vec![];
    for (j, (&n, &k)) in names.iter().zip(kinds).enumerate() {
        let at = |l: u64| items(l)[j];
        let vals = match text(k) { "int" => Vals::I(ints(at(a[2]))), "float" => Vals::F(fl(at(a[3])).into_owned()), "text" => Vals::S(items(at(a[4])).iter().map(|&s| text(s).as_bytes().to_vec()).collect()),
            "bool" => Vals::B(ints(at(a[5])).into_iter().map(|x| x != 0).collect()), _ => Vals::S(items(at(a[8])).iter().map(|&s| b(s).to_vec()).collect()) };
        cols.push(Out { name: text(n).to_string(), vals, missing: ints(at(a[6])).into_iter().map(|x| x != 0).collect(), text: text(k) == "text" })
    }
    crate::parquet::write(&cols, text(a[7]))
}
/// A list of numbers as Rust sees it, without a copy when it lies on its place in memory.
fn fl<'a>(v: u64) -> std::borrow::Cow<'a, [f64]> { let r = raw(v); if r.as_ptr() as usize % 8 == 0 { std::borrow::Cow::Borrowed(unsafe { std::slice::from_raw_parts(r.as_ptr() as *const f64, r.len() / 8) }) } else { std::borrow::Cow::Owned(r.chunks_exact(8).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect()) } }
fn ints(v: u64) -> Vec<i64> { raw(v).chunks_exact(8).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect() }
fn floats(c: &mut Ctx, v: Vec<f64>) -> u64 { let b = unsafe { std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 8) }; c.h.list_raw(zurvan_core::ek::W8, false, b) }
/// The line of a zone in the IANA database inside the program, every name with "" and the edition with "#".
fn tzdata(name: &str) -> &'static str {
    static T: std::sync::OnceLock<(String, String, std::collections::HashMap<String, (usize, usize)>)> = std::sync::OnceLock::new();
    let (all, names, at) = T.get_or_init(|| {
        let mut s = String::new(); flate2::read::GzDecoder::new(&include_bytes!("../data/tz.txt.gz")[..]).read_to_string(&mut s).expect("the time zones inside the program");
        let mut at = std::collections::HashMap::new(); let mut names = String::new(); let mut i = 0;
        for l in s.split_inclusive('\n') { if let Some(n) = l.split('\t').next().filter(|_| !l.starts_with('#')) { at.insert(n.to_string(), (i, i + l.trim_end().len())); names.push_str(n); names.push('\n') } i += l.len() }
        (s, names, at)
    });
    match name { "" => names.trim_end(), "#" => all.lines().next().unwrap_or("#").trim_start_matches('#'), _ => at.get(name).map(|&(a, b)| &all[a..b]).unwrap_or("") }
}
