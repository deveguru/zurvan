//! The packages of a project. `zurvan.json` names each one with its version, the fingerprint of its content and what it may
//! touch; the packages themselves lie in `.zurvan/`, so a project builds without a network and always the same.
use crate::{front, native::hex, pack::{self, Pack, alias}, run, update};
use serde_json::{Map, Value as J, json}; use sha2::Digest; use std::{collections::{BTreeMap, BTreeSet}, fs, path::{Path, PathBuf}};
const LIST: &str = "https://raw.githubusercontent.com/deveguru/zurvan/main/packages/list.json";
const LIMIT: usize = 8 << 20;
type Files = Vec<(String, String)>;

/// A package file: JSON with the name, the version, what it uses, and its sources. Nothing in it is ever run while adding.
struct Bundle { name: String, version: String, uses: BTreeMap<String, J>, files: Files }
fn bundle(b: &[u8]) -> Result<Bundle, String> {
    if b.len() > LIMIT { return Err("the package is larger than 8 MB".into()) } let j: J = serde_json::from_slice(b).map_err(|_| "this is not a package made by `zurvan pack`")?; let s = |k: &str| j[k].as_str().map(String::from).ok_or(format!("the package does not say its {k}"));
    let (name, version) = (s("name")?, s("version")?); alias(&name).ok_or(format!("`{name}` is not a package name; it looks like `ali/red-shop`"))?; number(&version).ok_or(format!("`{version}` is not a version; it looks like 1.2.0"))?; let mut files = vec![];
    for (n, t) in j["files"].as_object().ok_or("the package has no files")? { let ok = n.ends_with(".zur") && n.split('/').all(|p| !p.is_empty() && !p.starts_with('.') && p.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c))); if !ok { return Err(format!("the package holds `{n}`, which is not a source file")) } files.push((n.clone(), t.as_str().ok_or("damaged package")?.to_string())) }
    if files.is_empty() { return Err("the package has no files".into()) } files.sort(); Ok(Bundle { name, version, uses: j["packages"].as_object().map_or(BTreeMap::new(), |m| m.iter().map(|(k, v)| (k.clone(), v.clone())).collect()), files })
}
fn number(v: &str) -> Option<[u64; 3]> { let mut p = v.split('.'); let r = [p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?]; p.next().is_none().then_some(r) }
fn sum(b: &[u8]) -> String { hex(&sha2::Sha256::digest(b)) }
fn read(p: &Path) -> Result<Vec<u8>, String> { fs::read(p).map_err(|e| format!("{}: {e}", p.display())) }
fn folder(p: &Path) -> PathBuf { if p.is_dir() { p.into() } else { p.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new(".")).into() } }
fn list(j: &J) -> Vec<String> { j.as_array().map_or(vec![], |a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()) }
fn settings(d: &Path) -> Result<J, String> { let f = d.join("zurvan.json"); if !f.exists() { return Ok(json!({})) } serde_json::from_slice(&read(&f)?).map_err(|e| format!("{}: {e}", f.display())) }
fn kept(d: &Path, name: &str, version: &str) -> PathBuf { d.join(".zurvan").join(format!("{}-{version}.zpack", name.replace('/', "."))) }
/// A package that lies in a folder of its own, while somebody works on it.
fn local(d: &Path) -> Result<Bundle, String> {
    let j = settings(d)?; let at = d.display(); let name = j["name"].as_str().ok_or(format!("{at}: zurvan.json does not say the `name` of the package, for example \"ali/shop\""))?.to_string(); let version = j["version"].as_str().ok_or(format!("{at}: zurvan.json does not say the `version`, for example \"1.0.0\""))?.to_string();
    let base = d.display().to_string().replace('\\', "/"); let files = run::sources(d)?.into_iter().map(|(n, t)| (n.strip_prefix(&base).unwrap_or(&n).trim_start_matches('/').to_string(), t)).collect::<Files>();
    let uses = j["packages"].as_object().map_or(BTreeMap::new(), |m| m.iter().filter(|(_, v)| v["through"].is_null()).map(|(k, v)| (k.clone(), v.clone())).collect()); alias(&name).ok_or(format!("`{name}` is not a package name; it looks like `ali/red-shop`"))?; number(&version).ok_or(format!("`{version}` is not a version; it looks like 1.2.0"))?; Ok(Bundle { name, version, uses, files })
}
fn one(d: &Path, name: &str, e: &J) -> Result<Bundle, String> {
    let b = if let Some(p) = e["path"].as_str() { local(&d.join(p))? } else {
        let v = e["version"].as_str().ok_or(format!("zurvan.json: `{name}` has no version"))?; let want = e["sha256"].as_str().ok_or(format!("zurvan.json: `{name}` has no fingerprint (sha256)"))?; let f = kept(d, name, v); let b = read(&f).map_err(|e| format!("{e}\n  help: `zurvan add {name}` brings it back"))?;
        if sum(&b) != want { return Err(format!("{} is not the package that was allowed: its content has changed\n  help: if you trust the new one, add it again", f.display())) } bundle(&b)?
    }; if b.name != name { return Err(format!("the package calls itself `{}`, not `{name}`", b.name)) } Ok(b)
}
/// The packages of the project at `p`, checked against its `zurvan.json`.
pub fn packs(p: &Path) -> Result<Vec<Pack>, String> {
    let d = folder(p); let j = settings(&d)?; let Some(m) = j["packages"].as_object() else { return Ok(vec![]) }; let mut o: Vec<Pack> = vec![];
    for (name, e) in m { let b = one(&d, name, e)?; let alias = alias(name).unwrap(); if let Some(x) = o.iter().find(|x| x.alias == alias) { return Err(format!("{} and {name} would both be called `{alias}`", x.name)) } o.push(Pack { alias, sees: b.uses.keys().filter_map(|n| crate::pack::alias(n)).collect(), files: b.files, allow: list(&e["allow"]), through: !e["through"].is_null(), name: name.clone() }) } Ok(o)
}

/// The files of a zip archive, as GitHub makes them. Nothing is unpacked onto the disk.
fn unzip(b: &[u8]) -> Result<Files, String> {
    use std::io::Read; let bad = || "a damaged archive".to_string(); let n2 = |i: usize| b.get(i..i + 2).map(|x| u16::from_le_bytes([x[0], x[1]]) as usize).ok_or_else(bad); let n4 = |i: usize| b.get(i..i + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]]) as usize).ok_or_else(bad);
    let end = (0..b.len().saturating_sub(21)).rev().take(70_000).find(|i| b[*i..].starts_with(b"PK\x05\x06")).ok_or_else(bad)?; let (count, mut at) = (n2(end + 10)?, n4(end + 16)?); let (mut o, mut all) = (vec![], 0usize);
    for _ in 0..count { if !b.get(at..).is_some_and(|x| x.starts_with(b"PK\x01\x02")) { return Err(bad()) } let (how, packed, size, nl, el, cl, head) = (n2(at + 10)?, n4(at + 20)?, n4(at + 24)?, n2(at + 28)?, n2(at + 30)?, n2(at + 32)?, n4(at + 42)?); let name = String::from_utf8_lossy(b.get(at + 46..at + 46 + nl).ok_or_else(bad)?).into_owned(); at += 46 + nl + el + cl;
        if !(name.ends_with(".zur") || name.ends_with("zurvan.json")) { continue } all += size; if size > LIMIT || all > 4 * LIMIT { return Err("the archive is too large".into()) } let from = head + 30 + n2(head + 26)? + n2(head + 28)?; let raw = b.get(from..from + packed).ok_or_else(bad)?; let mut v = vec![];
        match how { 0 => v.extend_from_slice(raw), 8 => { flate2::read::DeflateDecoder::new(raw).take(LIMIT as u64 + 1).read_to_end(&mut v).map_err(|_| bad())?; } _ => return Err(bad()) } if let Ok(t) = String::from_utf8(v) { o.push((name, t)) } } Ok(o)
}
/// The one file that others add, always the same bytes for the same sources.
fn wrap(name: &str, version: &str, uses: &BTreeMap<String, J>, files: &Files) -> Vec<u8> {
    let uses: Map<String, J> = uses.iter().map(|(k, e)| (k.clone(), json!({"version": e["version"], "sha256": e["sha256"], "from": e["from"]}))).collect(); let files: Map<String, J> = files.iter().map(|(n, t)| (n.clone(), J::from(t.replace("\r\n", "\n")))).collect(); serde_json::to_vec(&json!({"name": name, "version": version, "packages": uses, "files": files})).unwrap()
}
/// `github:owner/repo`, with `@tag` or `@commit`: turned into the commit that it means right now, so it can never change later.
fn github(what: &str) -> Result<(Vec<u8>, String), String> {
    let (r, at) = what.split_once('@').unwrap_or((what, "HEAD")); let ok = |s: &str| !s.is_empty() && s.len() < 101 && s.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c)) && s != "." && s != ".."; let mut p = r.trim_end_matches('/').splitn(3, '/'); let (o, n, sub) = (p.next().unwrap_or(""), p.next().unwrap_or("").trim_end_matches(".git"), p.next().unwrap_or(""));
    if !ok(o) || !ok(n) || !sub.split('/').all(|s| s.is_empty() || ok(s)) || at.is_empty() || !at.chars().all(|c| c.is_ascii_alphanumeric() || "-_./".contains(c)) { return Err(format!("`{what}`: expected github:owner/repo, with @tag if you like")) }
    let commit = if at.len() == 40 && at.chars().all(|c| c.is_ascii_hexdigit()) { at.to_string() } else { let j: J = serde_json::from_slice(&update::get(&format!("https://api.github.com/repos/{o}/{n}/commits/{at}"))?).map_err(|_| "GitHub gave no answer that makes sense")?; j["sha"].as_str().filter(|s| s.len() == 40).ok_or(format!("{o}/{n} has no `{at}`"))?.to_string() };
    let base = if sub.is_empty() { String::new() } else { format!("{}/", sub.trim_matches('/')) }; let all: Files = unzip(&update::get(&format!("https://codeload.github.com/{o}/{n}/zip/{commit}"))?)?.into_iter().filter_map(|(k, t)| Some((k.split_once('/')?.1.strip_prefix(&base)?.to_string(), t))).collect();
    let j: J = serde_json::from_str(&all.iter().find(|f| f.0 == "zurvan.json").ok_or(format!("{o}/{n} is no Zurvan package: it has no zurvan.json"))?.1).map_err(|_| "its zurvan.json is damaged")?; let s = |k: &str| j[k].as_str().map(String::from).ok_or(format!("its zurvan.json does not say the `{k}`"));
    let mut files: Files = all.into_iter().filter(|f| f.0.ends_with(".zur") && !f.0.split('/').any(|p| p.starts_with('.') || p == "target")).collect(); files.sort(); let uses = j["packages"].as_object().map_or(BTreeMap::new(), |m| m.iter().filter(|(_, v)| v["through"].is_null()).map(|(k, v)| (k.clone(), v.clone())).collect());
    Ok((wrap(&s("name")?, &s("version")?, &uses, &files), format!("github:{o}/{n}{}@{commit}", if sub.is_empty() { String::new() } else { format!("/{}", sub.trim_matches('/')) })))
}
fn fetch(d: &Path, what: &str) -> Result<(Vec<u8>, String), String> {
    if let Some(g) = what.strip_prefix("github:").or_else(|| what.strip_prefix("https://github.com/").filter(|r| r.split('@').next().unwrap_or("").trim_end_matches('/').matches('/').count() == 1)) { return github(g) }
    if what.starts_with("https://") { return Ok((update::get(what)?, what.into())) } if what.contains("://") { return Err("only https addresses".into()) }
    let f = d.join(what); if f.is_file() { return Ok((read(&f)?, what.into())) } let f = PathBuf::from(what); if f.is_file() { return Ok((read(&f)?, what.into())) }
    // a name: the list says where it is and what its fingerprint must be, and the list itself is signed
    let (n, v) = what.split_once('@').map_or((what, None), |(a, b)| (a, Some(b))); if alias(n).is_none() { return Err(format!("there is no package `{what}`: give a name like `ali/shop`, an https address, or a file")) }
    let raw = update::get(LIST)?; update::signed(&raw, &update::get(&format!("{LIST}.sig"))?)?; let l: J = serde_json::from_slice(&raw).map_err(|_| "damaged list of packages")?;
    let all = l[n].as_object().ok_or(format!("the list has no package called `{n}`"))?; let v = match v { Some(v) => v.to_string(), None => all.keys().filter(|k| number(k).is_some()).max_by_key(|k| number(k)).ok_or("the list has no version of it")?.clone() };
    let e = &all.get(&v).ok_or(format!("the list has no version {v} of `{n}`"))?; let (url, want) = (e["url"].as_str().unwrap_or(""), e["sha256"].as_str().unwrap_or("")); if !url.starts_with("https://") { return Err("damaged list of packages".into()) } let b = update::get(url)?; if sum(&b) != want { return Err(format!("{url} is not the file of the signed list; nothing was changed")) } Ok((b, url.into()))
}
/// Adds a package, or another version of one. Whatever it touches has to be allowed by name.
pub fn add(at: &Path, what: &str, allow: &[String]) -> Result<String, String> {
    let d = folder(at); let mut j = settings(&d)?; if !j.is_object() { return Err("zurvan.json is not an object".into()) } let mut m: Map<String, J> = j["packages"].as_object().cloned().unwrap_or_default(); let mut told = String::new(); let mut save: Vec<(PathBuf, Vec<u8>)> = vec![];
    let mut todo: Vec<(String, Option<String>, Option<String>)> = vec![(what.into(), None, None)]; let mut asked = BTreeSet::new(); let mut refuse = vec![];
    while let Some((what, through, want)) = todo.pop() {
        let dir = [d.join(&what), PathBuf::from(&what)].into_iter().find(|p| p.is_dir()); let (b, mut e) = if let (Some(p), None) = (&dir, &through) { let rel = if d.join(&what).is_dir() { what.clone() } else { p.canonicalize().map_err(|e| e.to_string())?.display().to_string() }; let b = local(p)?; let v = b.version.clone(); (b, json!({"version": v, "path": rel})) }
            else { let (raw, from) = fetch(&d, &what)?; let h = sum(&raw); if want.as_ref().is_some_and(|w| *w != h) { return Err(format!("{what} is not the file that {} was made with; nothing was changed", through.unwrap_or_default())) } let b = bundle(&raw)?; save.push((kept(&d, &b.name, &b.version), raw)); let v = b.version.clone(); (b, json!({"version": v, "sha256": h, "from": from})) };
        // a name was asked for: another one may not come back
        if let (Some(_), Some(n)) = (alias(what.split('@').next().unwrap_or("")), dir.is_none().then(|| what.split('@').next().unwrap_or(""))) { if n != b.name && !d.join(&what).is_file() { return Err(format!("`{n}` was asked for, but the package calls itself `{}`; nothing was changed", b.name)) } }
        if !asked.insert(b.name.clone()) { continue } let old = m.get(&b.name).cloned();
        if let (Some(t), Some(o)) = (&through, &old) { if o["version"] != e["version"] { return Err(format!("{t} uses {} {}, but the project has {}; one version of a package at a time", b.name, b.version, o["version"].as_str().unwrap_or("?"))) } continue }
        let powers = front::powers(&b.files)?; let had = old.as_ref().map_or(vec![], |o| list(&o["allow"])); let mut may: Vec<String> = powers.iter().map(|p| p.0.clone()).filter(|s| pack::may(&had, s) || pack::may(allow, s)).flat_map(|s| { let from: &[String] = if pack::may(allow, &s) { allow } else { &had }; from.iter().filter(|a| a.split(':').next() == Some(&s)).cloned().collect::<Vec<_>>() }).collect(); may.sort(); may.dedup();
        for a in &may { if let Some((s, x)) = a.split_once(':') { if !["Http", "Tcp", "Fs"].contains(&s) { return Err(format!("`{s}` can only be allowed as a whole")) } if x.is_empty() || s != "Fs" && (x.contains('/') || x.contains(':')) { return Err(format!("`{a}`: expected a host like `{s}:api.example.com` or a folder like `Fs:data`")) } } }
        told += &format!("{} {}{}\n", b.name, b.version, old.as_ref().filter(|o| o["version"] != e["version"]).map_or(String::new(), |o| format!(" (was {})", o["version"].as_str().unwrap_or("?")))); if powers.is_empty() { told += "  touches nothing outside of the program\n" }
        for (s, f, at) in &powers { let new = !pack::may(&may, s); let part = pack::narrow(&may, s).map_or(String::new(), |l| format!(" only {}", l.join(", "))); told += &format!("  {} {s:8} {f}  ({at})\n", if new { "ASKS FOR" } else if pack::may(&had, s) { "may use " } else { "allowed " }); if !part.is_empty() { told.pop(); told += &format!("{part}\n") } if new { refuse.push(s.clone()) } }
        e["allow"] = json!(may); if let Some(t) = &through { e["through"] = json!(t) } else if let Some(o) = &old { if !o["through"].is_null() { e["through"] = J::Null } } if e["through"].is_null() { e.as_object_mut().unwrap().remove("through"); }
        for (n, x) in &b.uses { let from = x["from"].as_str().map(String::from); if m.contains_key(n) && !asked.contains(n) && m[n]["version"] == x["version"] { continue } let Some(from) = from else { return Err(format!("{} uses {n} from a folder; add that one first", b.name)) }; todo.push((from, Some(b.name.clone()), x["sha256"].as_str().map(String::from))) }
        m.insert(b.name, e);
    }
    if !refuse.is_empty() { refuse.sort(); refuse.dedup(); let mut all: Vec<_> = refuse.iter().chain(allow).cloned().collect(); all.sort(); all.dedup(); return Err(format!("nothing was added, because it asks for more than is allowed\n\n{told}\n  help: if that is right: zurvan add {what} --allow {}", all.join(","))) }
    let mut names: BTreeMap<String, String> = BTreeMap::new(); for n in m.keys() { if let Some(o) = names.insert(alias(n).unwrap_or_default(), n.clone()) { return Err(format!("{o} and {n} would both be called `{}`; nothing was changed", alias(n).unwrap_or_default())) } }
    for (p, b) in save { fs::create_dir_all(p.parent().unwrap()).and_then(|_| fs::write(&p, b)).map_err(|e| format!("{}: {e}", p.display()))? } j["packages"] = J::Object(m); write(&d, &j)?; tidy(&d, &j); Ok(format!("{told}use it as `{}.name(...)`", alias(asked.iter().find(|n| j["packages"][n.as_str()]["through"].is_null()).map_or("", |s| s)).unwrap_or_default()))
}
fn write(d: &Path, j: &J) -> Result<(), String> { let f = d.join("zurvan.json"); let t = d.join("zurvan.json.new"); fs::write(&t, serde_json::to_string_pretty(j).unwrap() + "\n").and_then(|_| fs::rename(&t, &f)).map_err(|e| format!("{}: {e}", f.display())) }
/// Package files that no entry names any more.
fn tidy(d: &Path, j: &J) { let keep: BTreeSet<PathBuf> = j["packages"].as_object().map_or(BTreeSet::new(), |m| m.iter().filter_map(|(n, e)| Some(kept(d, n, e["version"].as_str()?))).collect()); if let Ok(l) = fs::read_dir(d.join(".zurvan")) { for e in l.flatten() { let p = e.path(); if p.extension().is_some_and(|x| x == "zpack") && !keep.contains(&p) { let _ = fs::remove_file(p); } } } }
pub fn remove(at: &Path, name: &str) -> Result<String, String> {
    let d = folder(at); let mut j = settings(&d)?; let Some(m) = j["packages"].as_object_mut() else { return Err("this project has no packages".into()) }; if m.remove(name).is_none() { return Err(format!("this project has no package `{name}`")) }
    // what only it needed goes too
    loop { let gone: Vec<String> = m.iter().filter(|(_, e)| e["through"].as_str().is_some_and(|t| !m.contains_key(t))).map(|x| x.0.clone()).collect(); if gone.is_empty() { break } for g in gone { m.remove(&g); } } write(&d, &j)?; tidy(&d, &j); Ok(format!("{name} is gone"))
}
pub fn show(at: &Path) -> Result<String, String> {
    let d = folder(at); let j = settings(&d)?; let mut o = String::new(); for p in packs(at)? { let e = &j["packages"][&p.name]; o += &format!("{:14} {} {}{}\n", p.alias, p.name, e["version"].as_str().unwrap_or("?"), e["through"].as_str().map_or(String::new(), |t| format!("  (for {t})"))); for (s, f, _) in front::powers(&p.files)? { o += &format!("                 {} {s}: {f}\n", if pack::may(&p.allow, &s) { "may use" } else { "NOT ALLOWED" }); if let Some(l) = pack::narrow(&p.allow, &s) { o.pop(); o += &format!(", only {}\n", l.join(", ")) } } } Ok(if o.is_empty() { "this project has no packages; `zurvan add NAME` brings one".into() } else { o.trim_end().into() })
}
/// Makes the one file that others add. The same sources always give the same bytes.
pub fn make(at: &Path, out: Option<&str>) -> Result<String, String> {
    let d = folder(at); let b = local(&d)?; for (n, e) in &b.uses { if e["sha256"].is_null() { return Err(format!("`{n}` comes from a folder; add a published version of it first")) } } let packs = packs(at)?;
    if let Err((f, e)) = front::compile_with(vec![("<empty>".into(), "fn main() { }".into())], &packs.into_iter().map(|mut p| { p.through = true; p }).chain([Pack { alias: alias(&b.name).unwrap(), name: b.name.clone(), files: b.files.clone(), allow: front::powers(&b.files)?.into_iter().map(|p| p.0).collect(), sees: b.uses.keys().filter_map(|n| alias(n)).collect(), through: false }]).collect::<Vec<_>>()) { return Err(e.iter().map(|d| f.show(d)).collect::<Vec<_>>().join("\n\n")) }
    let raw = wrap(&b.name, &b.version, &b.uses, &b.files); let f = out.map_or_else(|| d.join(format!("{}-{}.zpack", b.name.replace('/', "."), b.version)), PathBuf::from); fs::write(&f, &raw).map_err(|e| format!("{}: {e}", f.display()))?; Ok(format!("{} ({} file(s), {:.1} KB)\nsha256 {}", f.display(), b.files.len(), raw.len() as f64 / 1e3, sum(&raw)))
}

#[cfg(test)] mod tests {
    use super::*;
    /// A small archive as GitHub makes them, one file stored and one packed; and whatever is damaged in it only gives an error.
    #[test] fn archives() {
        let mut z: Vec<u8> = vec![]; let mut end: Vec<u8> = vec![]; let files = [("r-1/zurvan.json", "{}", 0u16), ("r-1/a.zur", "fn main() { print(1) } // print print print", 8), ("r-1/x.png", "no", 0)];
        for (n, t, how) in files { let raw = if how == 8 { use std::io::Write; let mut e = flate2::write::DeflateEncoder::new(vec![], flate2::Compression::default()); e.write_all(t.as_bytes()).unwrap(); e.finish().unwrap() } else { t.as_bytes().to_vec() }; let at = z.len() as u32; let sizes = [raw.len() as u32, t.len() as u32]; let mut h: Vec<u8> = vec![]; for v in [20u16, 0, how, 0, 0] { h.extend(v.to_le_bytes()) } h.extend([0; 4]); for v in sizes { h.extend(v.to_le_bytes()) } h.extend((n.len() as u16).to_le_bytes()); h.extend([0; 2]);
            z.extend(b"PK\x03\x04"); z.extend(&h); z.extend(n.as_bytes()); z.extend(&raw); end.extend(b"PK\x01\x02\x14\x00"); end.extend(&h); end.extend([0; 10]); end.extend(at.to_le_bytes()); end.extend(n.as_bytes()); }
        let at = z.len() as u32; let n = files.len() as u16; let size = end.len() as u32; z.extend(&end); z.extend(b"PK\x05\x06\0\0\0\0"); z.extend(n.to_le_bytes()); z.extend(n.to_le_bytes()); z.extend(size.to_le_bytes()); z.extend(at.to_le_bytes()); z.extend([0; 2]);
        let f = unzip(&z).unwrap(); assert_eq!(f.len(), 2); assert_eq!(f[1], (files[1].0.to_string(), files[1].1.to_string()));
        for i in 0..z.len() { for v in [0u8, 0xff, 0x7f] { let mut d = z.clone(); d[i] = v; let _ = unzip(&d); } let _ = unzip(&z[..i]); }
        for bad in ["github:a", "github:../x", "github:a/..", "github:a/b@", "github:a/b@x y", "github:a/b/../c"] { assert!(github(bad.strip_prefix("github:").unwrap()).is_err(), "{bad}") }
    }
}
