//! `zurvan deploy`: one command from source to a running site on a cPanel host without a terminal.
//! Accounts are read from a file outside the project (ZURVAN_HOSTS or ~/.zurvan/hosts.json) and are never printed.
use crate::svc::{RT, WEB}; use serde_json::Value as J; use sha2::Digest;
const MARK: &str = "# made by zurvan deploy";
struct Host { server: String, user: String, token: String }
impl Host {
    fn call(&self, path: &str, form: Vec<(String, String)>) -> Result<J, String> { let body: String = form.iter().map(|(k, v)| format!("{}={}", enc(k), enc(v))).collect::<Vec<_>>().join("&"); self.post(path, "application/x-www-form-urlencoded".into(), body.into_bytes()) }
    fn post(&self, path: &str, kind: String, body: Vec<u8>) -> Result<J, String> {
        RT.block_on(async { let r = WEB.post(format!("https://{}:2083/{path}", self.server)).header("authorization", format!("cpanel {}:{}", self.user, self.token)).header("content-type", kind).body(body).send().await.map_err(|e| format!("{}: {}", self.server, if e.is_timeout() { "no answer in time" } else { "cannot connect" }))?;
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
fn enc(s: &str) -> String { s.bytes().map(|x| if x.is_ascii_alphanumeric() || b"-_.~".contains(&x) { (x as char).to_string() } else { format!("%{x:02X}") }).collect() }
pub fn deploy(program: Vec<u8>, to: &str, say: &dyn Fn(&str)) -> Result<String, String> {
    let f = std::env::var("ZURVAN_HOSTS").or_else(|_| std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).map(|h| format!("{h}/.zurvan/hosts.json"))).map_err(|_| "no home folder")?;
    let j: J = serde_json::from_str(&std::fs::read_to_string(&f).map_err(|e| format!("{f}: {e}"))?).map_err(|e| format!("{f}: {e}"))?; let h = &j[to]; if h.is_null() { return Err(format!("{f} has no host called `{to}`")) }
    let g = |k: &str| h[k].as_str().map(String::from).ok_or(format!("host `{to}` needs \"{k}\"")); let c = Host { server: g("server")?, user: g("user")?, token: g("token")? }; let (dir, url) = (g("folder")?.trim_matches('/').to_string(), g("url")?);
    let home = c.uapi("Variables/get_user_information", &[("name", "home")]).ok().and_then(|d| d["home"].as_str().map(String::from)).unwrap_or(format!("/home/{}", c.user));
    say("looking at the folder"); c.dir(&dir)?; let files = c.uapi("Fileman/list_files", &[("dir", &dir), ("show_hidden", "1")])?; let files: Vec<String> = files.as_array().map_or(vec![], |a| a.iter().filter_map(|x| x["file"].as_str().map(String::from)).collect());
    let mut old = String::new(); if !files.is_empty() { old = c.uapi("Fileman/get_file_content", &[("dir", &dir), ("file", ".htaccess")]).ok().and_then(|d| d["content"].as_str().map(String::from)).unwrap_or_default(); if !old.starts_with(MARK) { return Err(format!("{dir} already holds something else; choose an empty folder")) } }
    let key = format!("{home}/{dir}").replace('/', "_"); c.dir(".zurvan")?; c.mode(".zurvan", "0700")?;
    if let Some(e) = h["env"].as_object() { say("settings"); let t: String = e.iter().map(|(k, v)| format!("{k}={}\n", v.as_str().unwrap_or(""))).collect(); let n = format!("{key}.env"); c.upload(".zurvan", &n, t.as_bytes())?; c.mode(&format!(".zurvan/{n}"), "0600")?; }
    // every version has its own name; the site changes over in one step, when the rules point to the new one
    let name = format!("app-{}.cgi", &crate::native::hex(&sha2::Sha256::digest(&program))[..12]); let rules = |n: &str| format!("{MARK}\n# program {n}\nOptions +ExecCGI -Indexes\nAddHandler cgi-script .cgi\nRewriteEngine On\nRewriteRule .* - [E=HTTP_AUTHORIZATION:%{{HTTP:Authorization}}]\nRewriteCond %{{REQUEST_FILENAME}} !-f\nRewriteRule ^(.*)$ {n}/$1 [L]\n");
    let before = old.lines().find_map(|l| l.strip_prefix("# program ")).map(String::from);
    if files.contains(&name) { say("this version is already there") } else { say(&format!("uploading {:.1} MB", program.len() as f64 / 1e6)); c.upload(&dir, &name, &program)?; c.mode(&format!("{dir}/{name}"), "0755")?; }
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
