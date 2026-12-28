//! `zurvan deploy`: one command from source to a running site on a cPanel host without a terminal.
//! Accounts are read from a file outside the project (ZURVAN_HOSTS or ~/.zurvan/hosts.json) and are never printed.
use crate::svc::{RT, WEB}; use serde_json::Value as J; use sha2::Digest;
const MARK: &str = "# made by zurvan deploy";
/// What hosts put into an empty web folder themselves.
const OWN: [&str; 5] = [".well-known", "cgi-bin", "error_log", ".ftpquota", ".htaccess.bk"];
struct Host { server: String, user: String, token: String }
impl Host {
    fn call(&self, path: &str, form: Vec<(String, String)>) -> Result<J, String> { let body: String = form.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&"); self.post(path, "application/x-www-form-urlencoded".into(), body.into_bytes()) }
    fn post(&self, path: &str, kind: String, body: Vec<u8>) -> Result<J, String> {
        RT.block_on(async { let r = WEB.post(format!("https://{}:2083/{path}", self.server)).header("authorization", format!("cpanel {}:{}", self.user, self.token)).header("content-type", kind).timeout(std::time::Duration::from_secs(900)).body(body).send().await.map_err(|e| format!("{}: {}", self.server, if e.is_timeout() { "no answer in time" } else { "cannot connect" }))?;
            let s = r.status(); if s == 401 || s == 403 { return Err(format!("{}: the host refused the account or the token", self.server)) } r.json::<J>().await.map_err(|_| format!("{}: unexpected answer ({s})", self.server)) })
    }
    fn uapi(&self, f: &str, a: &[(&str, &str)]) -> Result<J, String> { let r = self.call(&format!("execute/{f}"), a.iter().map(|x| (x.0.into(), x.1.into())).collect())?; if r["status"] == 1 { Ok(r["data"].clone()) } else { Err(format!("{f}: {}", r["errors"][0].as_str().unwrap_or("failed"))) } }
    fn api2(&self, f: &str, a: &[(&str, &str)]) -> Result<J, String> { let mut v: Vec<(String, String)> = vec![("cpanel_jsonapi_user".into(), self.user.clone()), ("cpanel_jsonapi_apiversion".into(), "2".into()), ("cpanel_jsonapi_module".into(), "Fileman".into()), ("cpanel_jsonapi_func".into(), f.into())]; v.extend(a.iter().map(|x| (x.0.into(), x.1.into()))); Ok(self.call("json-api/cpanel", v)?["cpanelresult"].clone()) }
    fn upload(&self, dir: &str, name: &str, data: &[u8]) -> Result<(), String> {
        let b = "zurvan-7c1f0e5a94d24b3f"; let mut o = format!("--{b}\r\nContent-Disposition: form-data; name=\"dir\"\r\n\r\n{dir}\r\n--{b}\r\nContent-Disposition: form-data; name=\"overwrite\"\r\n\r\n1\r\n--{b}\r\nContent-Disposition: form-data; name=\"file-1\"; filename=\"{name}\"\r\nContent-Type: application/octet-stream\r\n\r\n").into_bytes(); o.extend(data); o.extend(format!("\r\n--{b}--\r\n").into_bytes());
        let r = self.post("execute/Fileman/upload_files", format!("multipart/form-data; boundary={b}"), o)?; if r["data"]["succeeded"] == 1 { Ok(()) } else { Err(format!("{name}: {}", r["data"]["uploads"][0]["reason"].as_str().or(r["errors"][0].as_str()).unwrap_or("upload failed"))) }
    }
    fn dir(&self, path: &str) -> Result<(), String> { let mut at = String::new(); for p in path.split('/').filter(|p| !p.is_empty()) { let up = if at.is_empty() { "/".to_string() } else { at.clone() }; let _ = self.api2("mkdir", &[("path", &up), ("name", p)])?; at = if at.is_empty() { p.into() } else { format!("{at}/{p}") } } Ok(()) }
    fn mode(&self, path: &str, m: &str) -> Result<(), String> { let r = self.api2("fileop", &[("op", "chmod"), ("sourcefiles", path), ("metadata", m)])?; if r["data"][0]["result"] == 1 { Ok(()) } else { Err(format!("the permissions of {path} could not be set")) } }
}
/// A tar file with one program, compressed.
fn tar_gz(name: &str, data: &[u8]) -> Vec<u8> {
    use std::io::Write; let mut h = [0u8; 512]; let mut put = |at: usize, v: &[u8]| h[at..at + v.len()].copy_from_slice(v); let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    put(0, name.as_bytes()); put(100, b"0000755\0"); put(108, b"0000000\0"); put(116, b"0000000\0"); put(124, format!("{:011o}\0", data.len()).as_bytes()); put(136, format!("{now:011o}\0").as_bytes()); put(148, b"        "); put(156, b"0"); put(257, b"ustar\x0000");
    let sum: u32 = h.iter().map(|b| *b as u32).sum(); h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes()); let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::best());
    for part in [&h[..], data, &vec![0; data.len().next_multiple_of(512) - data.len() + 1024]] { let _ = e.write_all(part); } e.finish().unwrap_or_default()
}
fn enc(s: &str) -> String { s.bytes().map(|x| if x.is_ascii_alphanumeric() || b"-_.~".contains(&x) { (x as char).to_string() } else { format!("%{x:02X}") }).collect() }
/// The files of a folder, with their paths inside it. Hidden ones stay at home.
fn inside(d: &std::path::Path, at: &str, out: &mut Vec<(String, Vec<u8>)>) -> Result<(), String> { for e in std::fs::read_dir(d).map_err(|e| format!("{}: {e}", d.display()))? { let e = e.map_err(|e| e.to_string())?; let n = e.file_name().to_string_lossy().into_owned(); if n.starts_with('.') { continue } let p = format!("{at}/{n}"); if e.path().is_dir() { inside(&e.path(), &p, out)? } else { out.push((p, std::fs::read(e.path()).map_err(|e| e.to_string())?)) } } Ok(()) }
/// `folder`: the folder `static` of the project, if it has one; the web server hands these out itself.
pub fn deploy(program: Vec<u8>, folder: Option<&std::path::Path>, to: &str, say: &dyn Fn(&str)) -> Result<String, String> {
    let f = std::env::var("ZURVAN_HOSTS").or_else(|_| std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(|h| format!("{h}/.zurvan/hosts.json"))).map_err(|_| "no home folder")?;
    let j: J = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| format!("{f}: {e}"))?; let h = &j[to]; if h.is_null() { return Err(format!("{f} has no host called `{to}`")) }
    let g = |k: &str| h[k].as_str().map(String::from).ok_or(format!("host `{to}` needs \"{k}\"")); let c = Host { server: g("server")?, user: g("user")?, token: g("token")? }; let (dir, url) = (g("folder")?.trim_matches('/').to_string(), g("url")?);
    let home = c.uapi("Variables/get_user_information", &[("name", "home")]).ok().and_then(|d| d["home"].as_str().map(String::from)).unwrap_or(format!("/home/{}", c.user));
    say("looking at the folder"); c.dir(&dir)?; let files = c.uapi("Fileman/list_files", &[("dir", &dir), ("show_hidden", "1")])?; let files: Vec<String> = files.as_array().map_or(vec![], |a| a.iter().filter_map(|x| x["file"].as_str().map(String::from)).filter(|f| !OWN.contains(&f.as_str())).collect());
    let mut old = String::new(); if !files.is_empty() { old = c.uapi("Fileman/get_file_content", &[("dir", &dir), ("file", ".htaccess")]).ok().and_then(|d| d["content"].as_str().map(String::from)).unwrap_or_default(); if !old.starts_with(MARK) { return Err(format!("{dir} already holds something else; choose an empty folder")) } }
    let key = format!("{home}/{dir}").replace('/', "_"); c.dir(".zurvan")?; c.mode(".zurvan", "0700")?;
    if let Some(e) = h["env"].as_object() { say("settings"); let t: String = e.iter().map(|(k, v)| format!("{k}={}\n", v.as_str().unwrap_or(""))).collect(); let n = format!("{key}.env"); c.upload(".zurvan", &n, t.as_bytes())?; c.mode(&format!(".zurvan/{n}"), "0600")?; }
    // a site with https is never shown without it; the place where hosts prove their certificates stays open
    let safe = if url.starts_with("https://") { "RewriteCond %{ENV:REDIRECT_STATUS} ^$\nRewriteCond %{HTTPS} !=on\nRewriteCond %{HTTP:X-Forwarded-Proto} !=https\nRewriteCond %{REQUEST_URI} !^/\\.well-known/\nRewriteRule .* https://%{HTTP_HOST}%{REQUEST_URI} [R=301,L]\n" } else { "" };
    // every version has its own name; the site changes over in one step, when the rules point to the new one
    let name = format!("app-{}.cgi", &crate::native::hex(&sha2::Sha256::digest(&program))[..12]); let rules = |n: &str| format!("{MARK}\n# program {n}\nOptions +ExecCGI -Indexes\nAddHandler cgi-script .cgi\nRewriteEngine On\n{safe}RewriteRule .* - [E=HTTP_AUTHORIZATION:%{{HTTP:Authorization}}]\nRewriteCond %{{REQUEST_FILENAME}} !-f\nRewriteRule ^(.*)$ {n}/$1 [L]\n");
    let before = old.lines().find_map(|l| l.strip_prefix("# program ")).map(String::from);
    if files.contains(&name) { say("this version is already there") } else { 
        // packed it is less than half as large; the host unpacks it with the right permissions
        let pack = tar_gz(&name, &program); let t = format!("{name}.tar.gz"); say(&format!("uploading {:.1} MB", pack.len() as f64 / 1e6)); c.upload(&dir, &t, &pack)?;
        let r = c.api2("fileop", &[("op", "extract"), ("sourcefiles", &format!("{dir}/{t}")), ("destfiles", &format!("{home}/{dir}"))])?; let _ = c.api2("fileop", &[("op", "unlink"), ("sourcefiles", &format!("{dir}/{t}"))]);
        let now = c.uapi("Fileman/list_files", &[("dir", &dir)])?; if !now.as_array().is_some_and(|a| a.iter().any(|x| x["file"] == name.as_str() && x["size"].as_str().map(String::from).unwrap_or(x["size"].to_string()) == program.len().to_string())) { return Err(format!("the host did not unpack the program: {}", r["error"].as_str().unwrap_or("no reason given"))) }
        c.mode(&format!("{dir}/{name}"), "0755")?;
    }
    if let Some(d) = folder.filter(|d| d.is_dir()) {
        // only what is new or different; the list of what is there lies outside the web folder
        let mut all = vec![]; inside(d, "static", &mut all)?; all.sort(); let list = format!("{key}.files"); let have: std::collections::HashMap<String, String> = c.uapi("Fileman/get_file_content", &[("dir", ".zurvan"), ("file", &list)]).ok().and_then(|d| serde_json::from_str(d["content"].as_str()?).ok()).unwrap_or_default();
        let sum = |b: &[u8]| crate::native::hex(&sha2::Sha256::digest(b)); let new: Vec<_> = all.iter().filter(|f| have.get(&f.0) != Some(&sum(&f.1))).collect(); if !new.is_empty() { say(&format!("{} file(s) of `static`", new.len())) } let mut made = std::collections::HashSet::new();
        for (p, b) in new { let (at, n) = p.rsplit_once('/').unwrap(); let at = format!("{dir}/{at}"); if made.insert(at.clone()) { c.dir(&at)? } c.upload(&at, n, b)? }
        let now: std::collections::BTreeMap<_, _> = all.iter().map(|f| (f.0.clone(), sum(&f.1))).collect(); c.upload(".zurvan", &list, serde_json::to_string(&now).unwrap().as_bytes())?;
    }
    c.upload(&dir, ".htaccess", rules(&name).as_bytes())?;
    say("checking"); let (s, b) = RT.block_on(async { let r = WEB.get(&url).send().await.map_err(|_| format!("{url}: no answer"))?; Ok::<_, String>((r.status().as_u16(), r.text().await.unwrap_or_default())) })?; if s >= 500 {
        // a version that does not work must not stay: go back to the one before
        let back = match before.clone().filter(|b| *b != name && files.contains(b)) { Some(b) => { c.upload(&dir, ".htaccess", rules(&b).as_bytes())?; "; the version before is active again" } None => "" };
        return Err(format!("{url} answers {s}: {}{back}; see ~/.zurvan/log.txt on the host", b.chars().take(200).collect::<String>()))
    }
    // keep this version and the one before
    for f in files.iter().filter(|f| f.starts_with("app") && f.ends_with(".cgi") && **f != name && Some(*f) != before.as_ref()) { let _ = c.api2("fileop", &[("op", "unlink"), ("sourcefiles", &format!("{dir}/{f}"))]); }
    Ok(format!("{url} answers {s}"))
}
