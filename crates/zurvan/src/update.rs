//! `zurvan update`: the newest release from GitHub, checked against its published SHA-256 before it takes the place of this program.
use crate::svc::{RT, WEB}; use sha2::Digest;
const API: &str = "https://api.github.com/repos/deveguru/zurvan/releases/latest";
fn get(url: &str) -> Result<Vec<u8>, String> { RT.block_on(async { let r = WEB.get(url).send().await.map_err(|_| "cannot reach GitHub".to_string())?; if r.status() == 404 { return Err("there is no published release yet".into()) } if !r.status().is_success() { return Err(format!("GitHub answered {}", r.status())) } r.bytes().await.map(|b| b.to_vec()).map_err(|_| "the download broke off".into()) }) }
fn number(v: &str) -> Vec<u64> { v.trim_start_matches('v').split('.').map(|x| x.parse().unwrap_or(0)).collect() }
pub fn update(only_look: bool) -> Result<String, String> {
    let j: serde_json::Value = serde_json::from_slice(&get(API)?).map_err(|_| "unexpected answer from GitHub")?; let new = j["tag_name"].as_str().ok_or("unexpected answer from GitHub")?; let have = env!("CARGO_PKG_VERSION");
    if number(new) <= number(have) { return Ok(format!("zurvan {have} is the newest version")) } if only_look { return Ok(format!("zurvan {new} is available, this is {have}; run `zurvan update`")) }
    let name = if cfg!(windows) { "zurvan-windows-x64.exe" } else { "zurvan-linux-x64" }; let link = |n: &str| j["assets"].as_array().and_then(|a| a.iter().find(|x| x["name"] == n)).and_then(|x| x["browser_download_url"].as_str()).filter(|u| u.starts_with("https://github.com/deveguru/zurvan/")).map(String::from).ok_or(format!("release {new} has no {n}"));
    let sums = String::from_utf8(get(&link("SHA256SUMS")?)?).map_err(|_| "damaged checksum file")?; let me = std::env::current_exe().map_err(|e| e.to_string())?;
    // both runtimes, so that `build --target` keeps working for the other system
    let mut ready = vec![]; for n in ["zurvan-windows-x64.exe", "zurvan-linux-x64"] {
        let want = sums.lines().find_map(|l| { let (h, f) = l.split_once(char::is_whitespace)?; (f.trim().trim_start_matches('*') == n).then(|| h.to_lowercase()) }).ok_or(format!("no checksum for {n}"))?; let d = get(&link(n)?)?; if crate::native::hex(&sha2::Sha256::digest(&d)) != want { return Err(format!("{n} does not match its checksum; nothing was changed")) }
        let to = if n == name { me.clone() } else { me.with_file_name(n) }; let tmp = to.with_extension("new"); std::fs::write(&tmp, d).map_err(|e| format!("{}: {e}", tmp.display()))?; #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o755)); } ready.push((tmp, to));
    }
    // a running program cannot be overwritten on Windows, but it can be moved aside
    for (tmp, to) in ready { let old = to.with_extension("old"); let _ = std::fs::remove_file(&old); let had = std::fs::rename(&to, &old).is_ok(); if let Err(e) = std::fs::rename(&tmp, &to) { if had { let _ = std::fs::rename(&old, &to); } return Err(format!("{}: {e}", to.display())) } #[cfg(unix)] let _ = std::fs::remove_file(&old); }
    Ok(format!("updated from {have} to {new}"))
}
