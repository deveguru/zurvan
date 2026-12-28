//! `zurvan update`. The list of the newest release is signed with a key that is not on GitHub, so somebody who takes over
//! the GitHub account can still not hand out a changed program.
use crate::svc::{RT, WEB}; use sha2::Digest;
const LIST: &str = "https://raw.githubusercontent.com/deveguru/zurvan/main/release/latest.txt";
const FILES: &str = "https://github.com/deveguru/zurvan/releases/download/";
const NAMES: [&str; 2] = ["zurvan-windows-x64.exe", "zurvan-linux-x64"];
/// The key in use and a spare one, kept apart, for the day the first is lost.
const KEYS: [&str; 2] = ["0aff0769044a4ff7b46d48ec33a5c6f339cb7a498119c1c72dd9099ddbb77938", "d4bc477b1920468ab9d655f7de55b9efa18d2447279085610618351078c3b194"];
pub fn get(url: &str) -> Result<Vec<u8>, String> { RT.block_on(async { let r = WEB.get(url).timeout(std::time::Duration::from_secs(3600)).send().await.map_err(|_| format!("cannot reach {}", url.split('/').nth(2).unwrap_or(url)))?; if r.status() == 404 { return Err(format!("{} is not there", url.split('?').next().unwrap_or(""))) } if !r.status().is_success() { return Err(format!("{} answered {}", url.split('/').nth(2).unwrap_or(url), r.status())) }
    let mut r = r; let mut o = vec![]; while let Some(b) = r.chunk().await.map_err(|_| "the download broke off")? { if o.len() + b.len() > 200 << 20 { return Err("the download is far too large".into()) } o.extend_from_slice(&b) } Ok(o) }) }
fn unhex(s: &str) -> Option<Vec<u8>> { let s = s.trim(); if !s.is_ascii() || s.len() % 2 != 0 { return None } (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect() }
fn number(v: &str) -> Option<[u64; 3]> { let mut p = v.split('.'); let r = [p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?]; p.next().is_none().then_some(r) }
#[derive(Debug, PartialEq)] pub struct List { pub version: String, pub until: u64, pub sums: Vec<(String, String)> }
/// Accepts a list only with a right signature of one of `keys`.
pub fn read(list: &[u8], sig: &[u8], keys: &[&str]) -> Result<List, String> {
    let s = std::str::from_utf8(sig).ok().and_then(unhex).ok_or("the release list has no valid signature; nothing was changed")?;
    if !keys.iter().filter_map(|k| unhex(k)).any(|k| ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, k).verify(list, &s).is_ok()) { return Err("the release list has no valid signature; nothing was changed".into()) }
    let t = std::str::from_utf8(list).map_err(|_| "damaged release list")?; let version = t.lines().find_map(|l| l.strip_prefix("version ")).filter(|v| number(v).is_some()).ok_or("damaged release list")?.to_string();
    let until = t.lines().find_map(|l| l.strip_prefix("until ")?.parse().ok()).ok_or("damaged release list")?;
    let mut sums = vec![]; for n in NAMES { let h = t.lines().find_map(|l| l.strip_suffix(n)?.strip_suffix("  ").filter(|h| h.len() == 64)).ok_or(format!("the release list has no {n}"))?; sums.push((n.to_string(), h.to_string())) } Ok(List { version, until, sums })
}
/// The list of packages is signed with the same keys as the releases.
pub fn signed(b: &[u8], sig: &[u8]) -> Result<(), String> { let s = std::str::from_utf8(sig).ok().and_then(unhex); if s.is_some_and(|s| KEYS.iter().filter_map(|k| unhex(k)).any(|k| ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, k).verify(b, &s).is_ok())) { Ok(()) } else { Err("the list of packages has no valid signature; nothing was changed".into()) } }
pub fn update(only_look: bool) -> Result<String, String> {
    let l = read(&get(LIST)?, &get(&format!("{LIST}.sig"))?, &KEYS)?; let have = env!("CARGO_PKG_VERSION"); let new = &l.version;
    // an old list, kept alive by somebody on the way, must not hide newer versions for ever
    if std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs()) > l.until { return Err("the release list is out of date; look at https://github.com/deveguru/zurvan".into()) }
    // never backwards: an old signed list must not bring back an old mistake
    if number(new) <= number(have) { return Ok(format!("zurvan {have} is the newest version")) } if only_look { return Ok(format!("zurvan {new} is available, this is {have}; run `zurvan update`")) }
    let me = std::env::current_exe().map_err(|e| e.to_string())?; let mine = NAMES[!cfg!(windows) as usize]; let to: Vec<_> = NAMES.iter().map(|n| if *n == mine { me.clone() } else { me.with_file_name(n) }).collect();
    // both runtimes, so that `build --target` keeps working for the other system
    let mut data = vec![]; for (n, want) in &l.sums { let d = get(&format!("{FILES}v{new}/{n}"))?; if crate::native::hex(&sha2::Sha256::digest(&d)) != *want { return Err(format!("{n} is not the signed file; nothing was changed")) } data.push(d) }
    replace(&to, &data)?;
    Ok(format!("updated from {have} to {new}"))
}
/// Puts all new files in place, or leaves everything as it was. The old ones stay beside them as `.old`.
fn replace(to: &[std::path::PathBuf], data: &[Vec<u8>]) -> Result<(), String> {
    use std::{fs, io::Write}; let side = |p: &std::path::Path, e: &str| p.with_file_name(format!("{}.{e}", p.file_name().unwrap_or_default().to_string_lossy()));
    // written through to the disk first: after a power cut there is a whole old or a whole new program
    let write = |p: &std::path::Path, d: &[u8]| -> std::io::Result<()> { let mut f = fs::File::create(p)?; f.write_all(d)?; #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; f.set_permissions(fs::Permissions::from_mode(0o755))?; } f.sync_all() };
    let clean = || for p in to { let _ = fs::remove_file(side(p, "new")); }; for (p, d) in to.iter().zip(data) { if let Err(e) = write(&side(p, "new"), d) { clean(); return Err(format!("{}: {e}; nothing was changed", p.display())) } }
    // a running program cannot be overwritten on Windows, but it can be moved aside
    let mut moved: Vec<(&std::path::PathBuf, bool)> = vec![]; for p in to {
        let old = side(p, "old"); let _ = fs::remove_file(&old); let had = p.exists(); let r = if had { fs::rename(p, &old) } else { Ok(()) }; if r.is_ok() { moved.push((p, had)) }
        if let Err(e) = r.and_then(|_| fs::rename(side(p, "new"), p)) { for (p, had) in moved.iter().rev() { let _ = fs::remove_file(p); if *had { let _ = fs::rename(side(p, "old"), p); } } clean(); return Err(format!("{}: {e}; the old version is back", p.display())) }
    } #[cfg(unix)] if let Some(d) = to[0].parent().and_then(|d| fs::File::open(d).ok()) { let _ = d.sync_all(); } Ok(())
}
#[cfg(test)] mod tests {
    #[test] fn all_or_nothing() {
        let d = std::env::temp_dir().join(format!("zurvan-update-{}", std::process::id())); let _ = std::fs::remove_dir_all(&d); std::fs::create_dir_all(&d).unwrap(); let (a, b) = (d.join("a.exe"), d.join("b")); fn read(p: &std::path::Path) -> Vec<u8> { std::fs::read(p).unwrap_or_default() } std::fs::write(&a, "1").unwrap();
        super::replace(&[a.clone(), b.clone()], &[b"2".to_vec(), b"2".to_vec()]).unwrap(); assert!(read(&a) == b"2" && read(&b) == b"2" && read(&d.join("a.exe.old")) == b"1");
        // the second file cannot be replaced (a folder with content is in the way of its old copy): the first one must come back too
        std::fs::create_dir_all(d.join("b.old/x")).unwrap(); assert!(super::replace(&[a.clone(), b.clone()], &[b"3".to_vec(), b"3".to_vec()]).is_err()); assert!(read(&a) == b"2" && read(&b) == b"2" && !d.join("a.exe.new").exists() && !d.join("b.new").exists()); std::fs::remove_dir_all(&d).unwrap();
    }
    use super::*; use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test] fn only_signed_lists() {
        let h = |b: &[u8]| crate::native::hex(b); let k = |s: u8| Ed25519KeyPair::from_seed_unchecked(&[s; 32]).unwrap(); let (a, b) = (k(1), k(2)); let keys = [h(a.public_key().as_ref())]; let keys: Vec<&str> = keys.iter().map(|s| s.as_str()).collect();
        let t = format!("version 9.1.0\nuntil 1\n{0}  zurvan-windows-x64.exe\n{0}  zurvan-linux-x64\n", "ab".repeat(32)); let s = h(a.sign(t.as_bytes()).as_ref()); assert_eq!(read(t.as_bytes(), s.as_bytes(), &keys).unwrap().version, "9.1.0");
        assert!(read(t.replace("9.1", "9.2").as_bytes(), s.as_bytes(), &keys).is_err()); assert!(read(t.as_bytes(), h(b.sign(t.as_bytes()).as_ref()).as_bytes(), &keys).is_err()); assert!(read(t.as_bytes(), b"", &keys).is_err()); assert!(read(t.as_bytes(), "é".as_bytes(), &keys).is_err());
        assert!(number("0.10.0") > number("0.9.9") && number("1.0") .is_none());
    }
}
