//! Libraries of npm in a project: `zurvan add npm:three` takes a package and the packages it needs from registry.npmjs.org, checks
//! each against the sum the registry gives (sha512), and keeps it in `node_modules`, the folder where Node looks too. `zurvan.json`
//! remembers what was asked for (`npm`) and every package with its version and sum (`npm-lock`), so `zurvan add npm:` brings the
//! same files back on another computer. A page built with `--target web` gets only the files that the libraries really load,
//! ES modules as they are and CommonJS packages in one ES module, every name of a package turned into the path of its file.
use crate::svc::{RT, WEB};
use serde_json::{json, Map, Value as J};
use sha2::Digest;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Component, Path, PathBuf};

const REGISTRY: &str = "https://registry.npmjs.org";

fn settings(d: &Path) -> Result<J, String> {
    let f = d.join("zurvan.json");
    if !f.exists() { return Ok(json!({})) }
    serde_json::from_slice(&fs::read(&f).map_err(|e| format!("{}: {e}", f.display()))?).map_err(|e| format!("{}: {e}", f.display()))
}
fn save(d: &Path, j: &J) -> Result<(), String> {
    let f = d.join("zurvan.json"); let t = d.join("zurvan.json.new");
    fs::write(&t, serde_json::to_string_pretty(j).unwrap() + "\n").and_then(|_| fs::rename(&t, &f)).map_err(|e| format!("{}: {e}", f.display()))
}
fn get(url: &str) -> Result<Vec<u8>, String> {
    RT.block_on(async {
        let r = WEB.get(url).header("user-agent", "zurvan-npm").header("accept", "application/json").send().await.map_err(|_| format!("{url}: no answer"))?;
        if r.status().as_u16() == 404 { return Err(format!("{url}: there is no such package")) }
        if !r.status().is_success() { return Err(format!("{url}: {}", r.status())) }
        r.bytes().await.map(|b| b.to_vec()).map_err(|e| e.to_string())
    })
}
fn path_of(name: &str) -> String { if name.starts_with('@') { name.replacen('/', "%2f", 1) } else { name.to_string() } }

// ---- versions as npm writes them: 1.2.3, ^1.2.3, ~1.2, >=1.0.0 <2.0.0, 1.x, *, 1.2.3 - 2.0.0, a || b
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
struct V(u64, u64, u64);
fn version(s: &str) -> Option<(V, bool)> {
    let s = s.trim().trim_start_matches(['v', '=']); let (core, pre) = match s.split_once(['-', '+']) { Some((c, p)) => (c, !p.is_empty() && s.contains('-')), None => (s, false) };
    let p: Vec<u64> = core.split('.').map(|x| x.parse().ok()).collect::<Option<_>>()?; if p.len() != 3 { return None }
    Some((V(p[0], p[1], p[2]), pre))
}
/// A version that may lack its last parts: "1", "1.2", "1.x", "*"; the parts that are there and how many.
fn partial(s: &str) -> Option<(V, usize)> {
    let s = s.trim().trim_start_matches(['v', '=']); let s = s.split(['-', '+']).next().unwrap_or("");
    if s.is_empty() || s == "*" || s == "x" || s == "X" { return Some((V(0, 0, 0), 0)) }
    let mut v = [0u64; 3]; let mut n = 0;
    for (i, x) in s.split('.').enumerate() { if i > 2 { return None } if ["x", "X", "*"].contains(&x) { break } v[i] = x.parse().ok()?; n = i + 1 }
    Some((V(v[0], v[1], v[2]), n))
}
fn up(v: V, n: usize) -> V { match n { 0 => V(u64::MAX, 0, 0), 1 => V(v.0 + 1, 0, 0), 2 => V(v.0, v.1 + 1, 0), _ => V(v.0, v.1, v.2 + 1) } }
/// The versions a range allows, as pairs of `from <= v < to`.
fn range(r: &str) -> Option<Vec<(V, V)>> {
    let mut out = vec![];
    for alt in r.split("||") {
        let alt = alt.trim(); let (mut lo, mut hi) = (V(0, 0, 0), V(u64::MAX, 0, 0));
        if let Some((a, b)) = alt.split_once(" - ") { let (x, _) = partial(a)?; let (y, n) = partial(b)?; out.push((x, if n == 3 { up(y, 3) } else { up(y, n) })); continue }
        let mut parts: Vec<String> = vec![]; let toks: Vec<&str> = alt.split_whitespace().collect(); let mut i = 0;
        while i < toks.len() { let t = toks[i]; if [">", ">=", "<", "<=", "=", "^", "~"].contains(&t) && i + 1 < toks.len() { parts.push(format!("{t}{}", toks[i + 1])); i += 2 } else { parts.push(t.into()); i += 1 } }
        if parts.is_empty() { parts.push("*".into()) }
        for p in parts {
            let p = p.as_str();
            let (op, rest) = [">=", "<=", ">", "<", "=", "^", "~>", "~"].iter().find(|o| p.starts_with(**o)).map_or(("", p), |o| (*o, &p[o.len()..]));
            let (v, n) = partial(rest)?;
            let (a, b) = match op {
                "^" => { let to = if n == 0 { up(v, 0) } else if v.0 > 0 || n == 1 { up(v, 1) } else if v.1 > 0 || n == 2 { up(v, 2) } else { up(v, 3) }; (v, to) }
                "~" | "~>" => (v, if n <= 1 { up(v, n) } else { up(v, 2) }),
                ">=" => (v, V(u64::MAX, 0, 0)), ">" => (if n == 3 { up(v, 3) } else { up(v, n) }, V(u64::MAX, 0, 0)),
                "<" => (V(0, 0, 0), if n == 0 { V(0, 0, 0) } else { v }), "<=" => (V(0, 0, 0), up(v, n.max(1).min(3))),
                _ => (v, up(v, n)),
            };
            lo = lo.max(a); hi = hi.min(b);
        }
        out.push((lo, hi));
    }
    Some(out)
}
/// The newest version of `all` that `want` allows; "latest" and "" take the version the makers call latest.
fn choose(info: &J, want: &str) -> Result<String, String> {
    let name = info["name"].as_str().unwrap_or("?"); let versions = info["versions"].as_object().ok_or(format!("{name}: the registry gives no versions"))?;
    let want = want.trim();
    if want.is_empty() || want == "latest" || info["dist-tags"][want].is_string() { let t = if want.is_empty() { "latest" } else { want }; return info["dist-tags"][t].as_str().map(String::from).ok_or(format!("{name}: no version is called {t}")) }
    if versions.contains_key(want.trim_start_matches(['v', '='])) { return Ok(want.trim_start_matches(['v', '=']).to_string()) }
    let r = range(want).ok_or(format!("{name}: `{want}` is no version or range that is understood"))?;
    versions.keys().filter_map(|k| version(k).filter(|(_, pre)| !pre).map(|(v, _)| (v, k))).filter(|(v, _)| r.iter().any(|(a, b)| v >= a && v < b)).max_by_key(|(v, _)| *v).map(|(_, k)| k.clone())
        .ok_or(format!("{name}: no version fits `{want}`"))
}

// ---- the archive of a package: a tar file packed with gzip, every file below one folder (mostly "package/")
fn unpack(tgz: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    use std::io::Read;
    let mut raw = vec![]; flate2::read::GzDecoder::new(tgz).take(512 << 20).read_to_end(&mut raw).map_err(|_| "a damaged archive".to_string())?;
    let mut out = vec![]; let mut i = 0; let mut long: Option<String> = None;
    while i + 512 <= raw.len() {
        let h = &raw[i..i + 512]; if h.iter().all(|&b| b == 0) { break }
        let field = |a: usize, b: usize| { let f = &h[a..b]; String::from_utf8_lossy(&f[..f.iter().position(|&c| c == 0).unwrap_or(f.len())]).to_string() };
        let size = usize::from_str_radix(field(124, 136).trim(), 8).unwrap_or(0); let kind = h[156];
        // the prefix of a long name is there only in POSIX archives; old GNU archives keep times in the same place
        let mut name = field(0, 100); let prefix = if &h[257..263] == b"ustar\0" { field(345, 500) } else { String::new() }; if !prefix.is_empty() { name = format!("{prefix}/{name}") }
        let body = raw.get(i + 512..i + 512 + size).ok_or("a damaged archive")?.to_vec(); i += 512 + size.div_ceil(512) * 512;
        match kind {
            b'x' => { for l in String::from_utf8_lossy(&body).lines() { if let Some(p) = l.split_once(" path=").map(|x| x.1) { long = Some(p.to_string()) } } continue }
            b'L' => { long = Some(String::from_utf8_lossy(&body).trim_end_matches('\0').to_string()); continue }
            b'0' | 0 | b'7' => {}
            _ => { long = None; continue }
        }
        let name = long.take().unwrap_or(name); let rest = name.split_once('/').map_or("", |x| x.1);
        let p = Path::new(rest); if rest.is_empty() || p.components().any(|c| !matches!(c, Component::Normal(_))) { continue }
        out.push((rest.to_string(), body));
    }
    Ok(out)
}

/// Takes `spec` ("three", "three@0.170", "@scope/x@^2") into the project at `at`, and what it needs; "" takes back everything in npm-lock.
pub fn add(at: &Path, spec: &str) -> Result<String, String> {
    let d = if at.is_dir() { at.to_path_buf() } else { at.parent().unwrap_or(Path::new(".")).to_path_buf() };
    let mut j = settings(&d)?; if !j.is_object() { return Err("zurvan.json is not an object".into()) }
    let mut asked: Map<String, J> = j["npm"].as_object().cloned().unwrap_or_default();
    let mut lock: BTreeMap<String, J> = j["npm-lock"].as_object().cloned().unwrap_or_default().into_iter().collect();
    let mut todo: Vec<(String, String, String)> = vec![]; // name, range, folder it goes into
    if spec.trim().is_empty() {
        if lock.is_empty() { return Err("zurvan.json names no npm package yet: `zurvan add npm:NAME`".into()) }
        let mut n = 0;
        for (dir, e) in &lock { let (name, v, sum) = (e["name"].as_str().unwrap_or(""), e["version"].as_str().unwrap_or(""), e["integrity"].as_str().unwrap_or("")); if d.join(dir).join("package.json").exists() { continue } take(&d, name, v, sum, &d.join(dir))?; n += 1 }
        return Ok(format!("{n} packages brought back from npm-lock"));
    }
    let (name, want) = split(spec);
    todo.push((name.clone(), want.clone(), format!("node_modules/{name}")));
    let mut told = vec![]; let mut seen: HashSet<String> = HashSet::new();
    while let Some((n, r, dir)) = todo.pop() {
        if !seen.insert(dir.clone()) { continue }
        let info: J = serde_json::from_slice(&get(&format!("{REGISTRY}/{}", path_of(&n)))?).map_err(|_| format!("{n}: the registry gives no JSON"))?;
        let v = choose(&info, &r)?; let meta = &info["versions"][&v];
        let sum = meta["dist"]["integrity"].as_str().unwrap_or(""); if !sum.starts_with("sha512-") { return Err(format!("{n}@{v}: the registry gives no sha512 sum, so it is not taken")) }
        let url = meta["dist"]["tarball"].as_str().ok_or(format!("{n}@{v}: no archive"))?;
        let have = lock.get(&dir).filter(|e| e["version"] == v && d.join(&dir).join("package.json").exists()).is_some();
        if !have { take_from(&d, &n, &v, sum, url, &d.join(&dir))?; told.push(format!("{n}@{v}")) }
        lock.insert(dir.clone(), json!({ "name": n, "version": v, "integrity": sum }));
        // what it needs: beside it at the top when the version there fits, otherwise inside its own node_modules
        if let Some(deps) = meta["dependencies"].as_object() {
            for (dn, dr) in deps {
                let dr = dr.as_str().unwrap_or("*");
                let top = format!("node_modules/{dn}");
                let fits = lock.get(&top).and_then(|e| version(e["version"].as_str().unwrap_or(""))).zip(range(dr)).is_some_and(|((x, _), rs)| rs.iter().any(|(a, b)| x >= *a && x < *b));
                let free = !lock.contains_key(&top) && !todo.iter().any(|t| t.2 == top);
                // one that waits for its turn at the top is taken there; two ranges of one package that do not meet are rare
                if fits || todo.iter().any(|t| t.2 == top) { continue }
                todo.push((dn.clone(), dr.to_string(), if free { top } else { format!("{dir}/node_modules/{dn}") }));
            }
        }
    }
    let v = lock[&format!("node_modules/{name}")]["version"].as_str().unwrap_or("").to_string();
    asked.insert(name.clone(), json!(if want.is_empty() { format!("^{v}") } else { want }));
    j["npm"] = J::Object(asked); j["npm-lock"] = J::Object(lock.into_iter().collect()); save(&d, &j)?;
    Ok(if told.is_empty() { format!("{name}@{v} is there already") } else { format!("added {}", told.join(", ")) })
}
fn split(spec: &str) -> (String, String) {
    let s = spec.trim(); let at = if let Some(rest) = s.strip_prefix('@') { rest.find('@').map(|i| i + 1) } else { s.find('@') };
    match at { Some(i) => (s[..i].to_string(), s[i + 1..].to_string()), None => (s.to_string(), String::new()) }
}
fn take(d: &Path, name: &str, v: &str, sum: &str, to: &Path) -> Result<(), String> {
    let info: J = serde_json::from_slice(&get(&format!("{REGISTRY}/{}/{v}", path_of(name)))?).map_err(|_| format!("{name}: the registry gives no JSON"))?;
    let url = info["dist"]["tarball"].as_str().ok_or(format!("{name}@{v}: no archive"))?; take_from(d, name, v, sum, url, to)
}
fn take_from(_d: &Path, name: &str, v: &str, sum: &str, url: &str, to: &Path) -> Result<(), String> {
    if !url.starts_with("https://") { return Err(format!("{name}@{v}: the archive is not on https")) }
    let b = get(url)?;
    if format!("sha512-{}", crate::native::b64(&sha2::Sha512::digest(&b))) != sum { return Err(format!("{name}@{v}: the archive is not the one the registry gives a sum for; nothing was kept")) }
    let files = unpack(&b)?; if files.is_empty() { return Err(format!("{name}@{v}: an empty archive")) }
    let tmp = to.with_extension("part"); let _ = fs::remove_dir_all(&tmp);
    for (p, data) in files { let f = tmp.join(&p); if let Some(up) = f.parent() { fs::create_dir_all(up).map_err(|e| e.to_string())? } fs::write(&f, data).map_err(|e| format!("{}: {e}", f.display()))? }
    let _ = fs::remove_dir_all(to); if let Some(up) = to.parent() { fs::create_dir_all(up).map_err(|e| e.to_string())? }
    fs::rename(&tmp, to).map_err(|e| format!("{}: {e}", to.display()))
}
/// Takes a package out of zurvan.json and node_modules, with what nobody else needs any more.
pub fn remove(at: &Path, name: &str) -> Result<String, String> {
    let d = if at.is_dir() { at.to_path_buf() } else { at.parent().unwrap_or(Path::new(".")).to_path_buf() };
    let mut j = settings(&d)?; let mut asked = j["npm"].as_object().cloned().unwrap_or_default();
    if asked.remove(name).is_none() { return Err(format!("zurvan.json has no npm package `{name}`")) }
    let lock: BTreeMap<String, J> = j["npm-lock"].as_object().cloned().unwrap_or_default().into_iter().collect();
    // what the packages that stay still need, from the top down
    let mut keep: HashSet<String> = HashSet::new(); let mut todo: Vec<String> = asked.keys().map(|n| format!("node_modules/{n}")).collect();
    while let Some(dir) = todo.pop() {
        if !keep.insert(dir.clone()) { continue }
        let pj: J = fs::read(d.join(&dir).join("package.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(J::Null);
        for dn in pj["dependencies"].as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default() { let inner = format!("{dir}/node_modules/{dn}"); todo.push(if lock.contains_key(&inner) { inner } else { format!("node_modules/{dn}") }) }
    }
    let mut gone = vec![]; let mut left = Map::new();
    for (dir, e) in lock { if keep.contains(&dir) { left.insert(dir, e); } else { let _ = fs::remove_dir_all(d.join(&dir)); gone.push(e["name"].as_str().unwrap_or("").to_string()) } }
    j["npm"] = J::Object(asked); j["npm-lock"] = J::Object(left); save(&d, &j)?; Ok(format!("removed {}", gone.join(", ")))
}

// ---- for a page: the files that are loaded, with every name of a package turned into a path
/// The file a package gives to a browser: `exports` with browser, import, module or default, then `module`, `browser`, `main`.
fn entry(pkg: &Path, sub: &str) -> Option<(PathBuf, bool)> {
    let pj: J = serde_json::from_slice(&fs::read(pkg.join("package.json")).ok()?).ok()?;
    let module_type = pj["type"] == "module";
    fn cond(x: &J, esm: &mut bool) -> Option<String> {
        match x {
            J::String(s) => Some(s.clone()),
            J::Array(a) => a.iter().find_map(|y| cond(y, esm)),
            J::Object(m) => { for k in ["browser", "import", "module", "default", "require"] { if let Some(y) = m.get(k) { if let Some(s) = cond(y, esm) { if k == "import" || k == "module" { *esm = true } return Some(s) } } } None }
            _ => None,
        }
    }
    let mut esm = false;
    let key = if sub.is_empty() { ".".to_string() } else { format!("./{sub}") };
    let picked = match &pj["exports"] {
        J::Null | J::Bool(_) | J::Number(_) => None,
        e @ (J::String(_) | J::Array(_)) => if key == "." { cond(e, &mut esm) } else { None },
        J::Object(m) if m.keys().all(|k| !k.starts_with('.')) => if key == "." { cond(&pj["exports"], &mut esm) } else { None },
        J::Object(m) => m.get(&key).and_then(|x| cond(x, &mut esm)).or_else(|| m.iter().find_map(|(k, x)| { let pre = k.strip_suffix('*')?; let rest = key.strip_prefix(pre)?; cond(x, &mut esm).map(|s| s.replace('*', rest)) })),
    };
    let file = if let Some(p) = picked { p } else if !sub.is_empty() { sub.to_string() } else if let Some(m) = pj["module"].as_str() { esm = true; m.to_string() } else if let Some(b) = pj["browser"].as_str() { b.to_string() } else { pj["main"].as_str().unwrap_or("index.js").to_string() };
    let f = file_of(&pkg.join(file.trim_start_matches("./")))?;
    let esm = esm || module_type || f.extension().is_some_and(|e| e == "mjs") || looks_esm(&fs::read_to_string(&f).unwrap_or_default());
    Some((f, esm))
}
fn file_of(p: &Path) -> Option<PathBuf> {
    if p.is_file() { return Some(p.to_path_buf()) }
    for ext in ["js", "mjs", "cjs", "json"] { let f = PathBuf::from(format!("{}.{ext}", p.display())); if f.is_file() { return Some(f) } }
    for i in ["index.js", "index.mjs", "index.cjs"] { if p.join(i).is_file() { return Some(p.join(i)) } }
    None
}
fn looks_esm(src: &str) -> bool { regex::Regex::new(r"(?m)^\s*(import\s*[{*'\x22]|import\s+[\w$]|export\s*[{*]|export\s+(default|const|let|var|function|class|async)\b)").unwrap().is_match(src) }
/// The folder of the package that a file inside `from` gets for the name `name`, as Node looks: node_modules upwards.
fn package_dir(root: &Path, from: &Path, name: &str) -> Option<PathBuf> {
    let mut d = from.parent();
    while let Some(x) = d { let c = x.join("node_modules").join(name); if c.join("package.json").is_file() { return Some(c) } if x == root { break } d = x.parent() }
    let c = root.join("node_modules").join(name); c.join("package.json").is_file().then_some(c)
}
fn bare(s: &str) -> Option<(String, String)> {
    if s.starts_with('.') || s.starts_with('/') || s.contains("://") || s.starts_with("node:") { return None }
    let mut p = s.splitn(if s.starts_with('@') { 3 } else { 2 }, '/'); let a = p.next()?; let name = if s.starts_with('@') { format!("{a}/{}", p.next()?) } else { a.to_string() };
    Some((name, p.next().unwrap_or("").to_string()))
}
fn rel(from: &Path, to: &Path) -> String {
    let a: Vec<_> = from.parent().unwrap_or(Path::new("")).components().collect(); let b: Vec<_> = to.components().collect();
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut s = String::new(); for _ in same..a.len() { s.push_str("../") } if s.is_empty() { s.push_str("./") }
    s + &b[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/")
}

struct Copy { root: PathBuf, out: PathBuf, done: HashMap<PathBuf, PathBuf>, size: usize }
impl Copy {
    /// Where a file of the project goes in the page.
    fn place(&self, f: &Path) -> PathBuf { self.out.join(f.strip_prefix(&self.root).unwrap_or(f)) }
    fn esm(&mut self, f: &Path) -> Result<PathBuf, String> {
        if let Some(p) = self.done.get(f) { return Ok(p.clone()) }
        let to = self.place(f); self.done.insert(f.to_path_buf(), to.clone());
        let src = fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
        let re = regex::Regex::new(r#"(?m)((?:^|[;\s}])(?:import|export)\s*(?:[\w$*{}\s,]+?\s*from\s*)?|\bimport\s*\(\s*)(['"])([^'"\n]+)(['"])"#).unwrap();
        let url = regex::Regex::new(r#"new\s+URL\(\s*['"]([^'"]+)['"]\s*,\s*import\.meta\.url"#).unwrap();
        for m in url.captures_iter(&src) { let a = f.parent().unwrap().join(&m[1]); if a.is_file() { self.raw(&a)? } }
        let mut out = String::new(); let mut last = 0;
        for c in re.captures_iter(&src) {
            let spec = &c[3]; let g = c.get(3).unwrap();
            let target = if spec.starts_with('.') { file_of(&f.parent().unwrap().join(spec)).map(|t| (t, true)) } else if let Some((n, sub)) = bare(spec) { package_dir(&self.root, f, &n).and_then(|p| entry(&p, &sub)) } else { None };
            let Some((t, is_esm)) = target else { if spec.starts_with('.') || bare(spec).is_some() { return Err(format!("{}: `{spec}` is not found; is it a package that is not added yet?", f.display())) } continue };
            let placed = if t.extension().is_some_and(|e| e == "json") { self.raw(&t)?; self.place(&t) } else if is_esm { self.esm(&t)? } else { self.cjs(&t)? };
            out.push_str(&src[last..g.start()]); out.push_str(&rel(&to, &placed)); last = g.end();
        }
        out.push_str(&src[last..]); self.write(&to, out.as_bytes())?; Ok(to)
    }
    fn raw(&mut self, f: &Path) -> Result<(), String> { if self.done.contains_key(f) { return Ok(()) } let to = self.place(f); self.done.insert(f.to_path_buf(), to.clone()); let b = fs::read(f).map_err(|e| e.to_string())?; self.write(&to, &b) }
    fn write(&mut self, to: &Path, b: &[u8]) -> Result<(), String> { self.size += b.len(); if let Some(up) = to.parent() { fs::create_dir_all(up).map_err(|e| e.to_string())? } fs::write(to, b).map_err(|e| format!("{}: {e}", to.display())) }
    /// A CommonJS package as one ES module: every file it requires inside, `module.exports` as what it gives.
    fn cjs(&mut self, f: &Path) -> Result<PathBuf, String> {
        if let Some(p) = self.done.get(f) { return Ok(p.clone()) }
        let to = PathBuf::from(format!("{}.zurvan.mjs", self.place(f).display())); self.done.insert(f.to_path_buf(), to.clone());
        let req = regex::Regex::new(r#"\brequire\(\s*['"]([^'"]+)['"]\s*\)"#).unwrap();
        let mut ids: HashMap<PathBuf, usize> = HashMap::new(); let mut order: Vec<PathBuf> = vec![]; let mut maps: Vec<BTreeMap<String, usize>> = vec![];
        ids.insert(f.to_path_buf(), 0); order.push(f.to_path_buf()); maps.push(BTreeMap::new());
        let mut i = 0;
        while i < order.len() {
            let file = order[i].clone(); let src = fs::read_to_string(&file).unwrap_or_default();
            if file.extension().is_some_and(|e| e != "json") {
                for c in req.captures_iter(&src) {
                    let s = c[1].to_string();
                    let t = if s.starts_with('.') { file_of(&file.parent().unwrap().join(&s)) } else if let Some((n, sub)) = bare(&s) { package_dir(&self.root, &file, &n).and_then(|p| if sub.is_empty() { let pj: J = fs::read(p.join("package.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(J::Null); file_of(&p.join(pj["main"].as_str().unwrap_or("index.js"))) } else { file_of(&p.join(&sub)) }) } else { None };
                    let Some(t) = t else { continue }; // a module of Node itself, such as fs: it gives an empty object in a page
                    let id = *ids.entry(t.clone()).or_insert_with(|| { order.push(t.clone()); maps.push(BTreeMap::new()); order.len() - 1 });
                    maps[i].insert(s, id);
                }
            }
            i += 1;
        }
        let mut out = String::from("// Made by `zurvan build --target web` from a CommonJS package.\nconst process = globalThis.process ?? { env: { NODE_ENV: \"production\" } }, global = globalThis;\nconst defs = [], cache = [], maps = [];\nconst need = i => { if (cache[i]) return cache[i].exports; const module = cache[i] = { exports: {} }; defs[i].call(module.exports, module, module.exports, s => s in maps[i] ? need(maps[i][s]) : {}); return module.exports };\n");
        for (k, file) in order.iter().enumerate() {
            let src = fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
            if file.extension().is_some_and(|e| e == "json") { out.push_str(&format!("defs[{k}] = function (module) {{ module.exports = {} }};\n", src.trim())) } else { out.push_str(&format!("defs[{k}] = function (module, exports, require) {{\n{src}\n}};\n")) }
            out.push_str(&format!("maps[{k}] = {};\n", serde_json::to_string(&maps[k]).unwrap()));
        }
        out.push_str("export const __zurvan_cjs = true;\nexport default need(0);\n");
        self.write(&to, out.as_bytes())?; Ok(to)
    }
}
/// Copies what the npm packages of the project at `src` load into the page in `out`; the answer: each package and the path of its
/// file, beside zurvan.js.
pub fn page(src: &Path, out: &Path) -> Result<Vec<(String, String)>, String> {
    let mut d = if src.is_dir() { src.to_path_buf() } else { src.parent().unwrap_or(Path::new(".")).to_path_buf() };
    if let Ok(c) = d.canonicalize() { d = c }
    let mut at = Some(d.clone()); let root = loop { match at { Some(x) if x.join("zurvan.json").is_file() => break x, Some(x) => at = x.parent().map(Path::to_path_buf), None => return Ok(vec![]) } };
    let j = settings(&root)?; let Some(asked) = j["npm"].as_object() else { return Ok(vec![]) };
    let mut c = Copy { root: root.clone(), out: out.to_path_buf(), done: HashMap::new(), size: 0 }; let mut libs = vec![];
    for name in asked.keys() {
        let p = root.join("node_modules").join(name); if !p.join("package.json").is_file() { return Err(format!("the npm package `{name}` is in zurvan.json but not in node_modules: `zurvan add npm:` brings it")) }
        let (f, esm) = entry(&p, "").ok_or(format!("{name}: the package names no file for a page"))?;
        let placed = if esm { c.esm(&f)? } else { c.cjs(&f)? };
        libs.push((name.clone(), rel(&out.join("zurvan.js"), &placed)));
    }
    Ok(libs)
}

#[cfg(test)] mod tests {
    use super::*;
    fn pick(r: &str, all: &[&str]) -> Option<String> { let info = json!({ "name": "x", "dist-tags": { "latest": all[all.len() - 1] }, "versions": all.iter().map(|v| (v.to_string(), json!({}))).collect::<Map<_, _>>() }); choose(&info, r).ok() }
    #[test] fn ranges_as_npm_reads_them() {
        let all = ["0.9.0", "1.0.0", "1.2.3", "1.2.9", "1.3.0", "1.10.1", "2.0.0-beta.1", "2.0.0", "2.4.1"];
        for (r, want) in [("^1.2.3", "1.10.1"), ("~1.2.3", "1.2.9"), ("1.2.x", "1.2.9"), ("1", "1.10.1"), ("*", "2.4.1"), ("", "2.4.1"), (">=1.2.0 <1.3.0", "1.2.9"), ("1.0.0 - 1.2.3", "1.2.3"), ("^0.9", "0.9.0"), ("<2", "1.10.1"), ("^2.0.0-beta.1", "2.4.1"), ("0.9.0 || ^2", "2.4.1"), ("1.2.3", "1.2.3"), ("<=1.2", "1.2.9"), ("~1", "1.10.1")] {
            assert_eq!(pick(r, &all).as_deref(), Some(want), "{r}");
        }
        assert_eq!(pick("^3", &all), None); assert_eq!(pick("^0.0.1", &["0.0.1", "0.0.2"]).as_deref(), Some("0.0.1"));
        assert_eq!(split("@noble/hashes@^1.4"), ("@noble/hashes".into(), "^1.4".into())); assert_eq!(split("three"), ("three".into(), String::new()));
        assert_eq!(bare("@a/b/c/d.js"), Some(("@a/b".into(), "c/d.js".into()))); assert_eq!(bare("./x"), None); assert_eq!(rel(Path::new("o/node_modules/a/x.js"), Path::new("o/node_modules/b/y.js")), "../b/y.js");
    }
}
