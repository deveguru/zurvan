//! `zurvan update`. The list of the newest release is signed with a key that is not on GitHub, so somebody who takes over
//! the GitHub account can still not hand out a changed program.
use crate::svc::{RT, WEB}; use sha2::Digest;
const LIST: &str = "https://raw.githubusercontent.com/deveguru/zurvan/main/release/latest.txt";
const FILES: &str = "https://github.com/deveguru/zurvan/releases/download/";
const NAMES: [&str; 2] = ["zurvan-windows-x64.exe", "zurvan-linux-x64"];
/// The key in use and a spare one, kept apart, for the day the first is lost.
const KEYS: [&str; 2] = ["0aff0769044a4ff7b46d48ec33a5c6f339cb7a498119c1c72dd9099ddbb77938", "d4bc477b1920468ab9d655f7de55b9efa18d2447279085610618351078c3b194"];
fn get(url: &str) -> Result<Vec<u8>, String> { RT.block_on(async { let r = WEB.get(url).send().await.map_err(|_| "cannot reach GitHub".to_string())?; if r.status() == 404 { return Err("there is no published release yet".into()) } if !r.status().is_success() { return Err(format!("GitHub answered {}", r.status())) } r.bytes().await.map(|b| b.to_vec()).map_err(|_| "the download broke off".into()) }) }
fn unhex(s: &str) -> Option<Vec<u8>> { let s = s.trim(); if !s.is_ascii() || s.len() % 2 != 0 { return None } (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect() }
fn number(v: &str) -> Option<[u64; 3]> { let mut p = v.split('.'); let r = [p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?]; p.next().is_none().then_some(r) }
#[derive(Debug, PartialEq)] pub struct List { pub version: String, pub sums: Vec<(String, String)> }
/// Accepts a list only with a right signature of one of `keys`.
pub fn read(list: &[u8], sig: &[u8], keys: &[&str]) -> Result<List, String> {
    let s = std::str::from_utf8(sig).ok().and_then(unhex).ok_or("the release list has no valid signature; nothing was changed")?;
    if !keys.iter().filter_map(|k| unhex(k)).any(|k| ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, k).verify(list, &s).is_ok()) { return Err("the release list has no valid signature; nothing was changed".into()) }
    let t = std::str::from_utf8(list).map_err(|_| "damaged release list")?; let version = t.lines().find_map(|l| l.strip_prefix("version ")).filter(|v| number(v).is_some()).ok_or("damaged release list")?.to_string();
    let mut sums = vec![]; for n in NAMES { let h = t.lines().find_map(|l| l.strip_suffix(n)?.strip_suffix("  ").filter(|h| h.len() == 64)).ok_or(format!("the release list has no {n}"))?; sums.push((n.to_string(), h.to_string())) } Ok(List { version, sums })
}
pub fn update(only_look: bool) -> Result<String, String> {
    let l = read(&get(LIST)?, &get(&format!("{LIST}.sig"))?, &KEYS)?; let have = env!("CARGO_PKG_VERSION"); let new = &l.version;
    // never backwards: an old signed list must not bring back an old mistake
    if number(new) <= number(have) { return Ok(format!("zurvan {have} is the newest version")) } if only_look { return Ok(format!("zurvan {new} is available, this is {have}; run `zurvan update`")) }
    let me = std::env::current_exe().map_err(|e| e.to_string())?; let mine = NAMES[!cfg!(windows) as usize]; let mut ready = vec![];
    // both runtimes, so that `build --target` keeps working for the other system
    for (n, want) in &l.sums {
        let d = get(&format!("{FILES}v{new}/{n}"))?; if crate::native::hex(&sha2::Sha256::digest(&d)) != *want { return Err(format!("{n} is not the signed file; nothing was changed")) }
        let to = if n == mine { me.clone() } else { me.with_file_name(n) }; let tmp = to.with_extension("new"); std::fs::write(&tmp, d).map_err(|e| format!("{}: {e}", tmp.display()))?; #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)); } ready.push((tmp, to));
    }
    // a running program cannot be overwritten on Windows, but it can be moved aside
    for (tmp, to) in ready { let old = to.with_extension("old"); let _ = std::fs::remove_file(&old); let had = std::fs::rename(&to, &old).is_ok(); if let Err(e) = std::fs::rename(&tmp, &to) { if had { let _ = std::fs::rename(&old, &to); } return Err(format!("{}: {e}", to.display())) } #[cfg(unix)] let _ = std::fs::remove_file(&old); }
    Ok(format!("updated from {have} to {new}"))
}
#[cfg(test)] mod tests {
    use super::*; use ring::signature::{Ed25519KeyPair, KeyPair};
    #[test] fn only_signed_lists() {
        let h = |b: &[u8]| crate::native::hex(b); let k = |s: u8| Ed25519KeyPair::from_seed_unchecked(&[s; 32]).unwrap(); let (a, b) = (k(1), k(2)); let keys = [h(a.public_key().as_ref())]; let keys: Vec<&str> = keys.iter().map(|s| s.as_str()).collect();
        let t = format!("version 9.1.0\n{0}  zurvan-windows-x64.exe\n{0}  zurvan-linux-x64\n", "ab".repeat(32)); let s = h(a.sign(t.as_bytes()).as_ref()); assert_eq!(read(t.as_bytes(), s.as_bytes(), &keys).unwrap().version, "9.1.0");
        assert!(read(t.replace("9.1", "9.2").as_bytes(), s.as_bytes(), &keys).is_err()); assert!(read(t.as_bytes(), h(b.sign(t.as_bytes()).as_ref()).as_bytes(), &keys).is_err()); assert!(read(t.as_bytes(), b"", &keys).is_err()); assert!(read(t.as_bytes(), "é".as_bytes(), &keys).is_err());
        assert!(number("0.10.0") > number("0.9.9") && number("1.0") .is_none());
    }
}
