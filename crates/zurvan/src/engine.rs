//! `zurvan engine`: open-source engines (Blender, ffmpeg, Godot, llama.cpp, whisper.cpp, pandoc, three.js) taken from where their
//! makers publish them, checked against the sums the makers publish, kept in ~/.zurvan/engines and brought up to date. Never in a project.
//! A program finds them by `Engine.path("blender")`: the setting ZURVAN_BLENDER, then the one chosen here, then the system.
#[cfg(feature = "full")] use crate::svc::{RT, WEB}; use serde_json::Value as J; #[cfg(feature = "full")] use sha2::Digest; #[cfg(feature = "full")] use std::io::Write; use std::{fs, path::{Path, PathBuf}};
const WIN: bool = cfg!(windows);
/// How an engine is found: `from` says where its maker publishes it; `exe` is the program inside the archive.
struct Spec { name: &'static str, about: &'static str, from: From, exe: &'static [&'static str] }
enum From { Blender, Ffmpeg, Github { repo: &'static str, win: &'static str, linux: &'static str }, Npm(&'static str), /** the system has it, or the person installs it */ System(&'static str) }
const ALL: &[Spec] = &[
    Spec { name: "blender", about: "3D: modelling, rendering, glTF, FBX, OBJ, STL, USD", from: From::Blender, exe: &["blender"] },
    Spec { name: "ffmpeg", about: "every video and sound format", from: From::Ffmpeg, exe: &["ffmpeg", "ffprobe"] },
    Spec { name: "godot", about: "games, built and exported", from: From::Github { repo: "godotengine/godot", win: r"^Godot_v[\d.]+-stable_win64\.exe\.zip$", linux: r"^Godot_v[\d.]+-stable_linux\.x86_64\.zip$" }, exe: &["Godot_v"] },
    Spec { name: "llama", about: "language models on this computer (llama.cpp)", from: From::Github { repo: "ggml-org/llama.cpp", win: r"^llama-b\d+-bin-win-cpu-x64\.zip$", linux: r"^llama-b\d+-bin-ubuntu-x64\.tar\.gz$" }, exe: &["llama-cli", "llama-server", "llama-completion"] },
    Spec { name: "whisper", about: "speech to text on this computer (whisper.cpp)", from: From::Github { repo: "ggml-org/whisper.cpp", win: r"^whisper-bin-x64\.zip$", linux: r"^whisper-bin-ubuntu-x64\.tar\.gz$" }, exe: &["whisper-cli"] },
    Spec { name: "pandoc", about: "documents from one format to another", from: From::Github { repo: "jgm/pandoc", win: r"^pandoc-[\d.]+-windows-x86_64\.zip$", linux: r"^pandoc-[\d.]+-linux-amd64\.tar\.gz$" }, exe: &["pandoc"] },
    Spec { name: "three", about: "3D in the browser (three.js), for pages", from: From::Npm("three"), exe: &["build/three.module.js"] },
    Spec { name: "libreoffice", about: "office files to PDF and back", from: From::System("https://www.libreoffice.org/download/"), exe: &["soffice"] },
    Spec { name: "inkscape", about: "vector drawings", from: From::System("https://inkscape.org/release/"), exe: &["inkscape"] },
    Spec { name: "tesseract", about: "text in pictures", from: From::System("https://github.com/tesseract-ocr/tesseract"), exe: &["tesseract"] },
];
fn home() -> Result<PathBuf, String> { Ok(PathBuf::from(std::env::var("ZURVAN_ENGINES").or_else(|_| std::env::var(if WIN { "USERPROFILE" } else { "HOME" }).map(|h| format!("{h}/.zurvan/engines"))).map_err(|_| "no home folder")?)) }
fn spec(n: &str) -> Result<&'static Spec, String> { ALL.iter().find(|s| s.name == n).ok_or_else(|| format!("there is no engine `{n}`; there are {}", ALL.iter().map(|s| s.name).collect::<Vec<_>>().join(", "))) }
fn exe(n: &str) -> String { if WIN && !n.contains('.') { format!("{n}.exe") } else { n.into() } }
/// The one chosen with `add` or `update`: ~/.zurvan/engines/NAME/current.json.
fn current(n: &str) -> Option<J> { serde_json::from_str(&fs::read_to_string(home().ok()?.join(n).join("current.json")).ok()?).ok() }
fn on_path(file: &str) -> Option<PathBuf> { std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(file)).find(|f| f.is_file())) }
/// Places where installers put them, for an engine that was not added here.
fn usual(s: &Spec) -> Vec<PathBuf> {
    let f = exe(s.exe[0]); let mut v = vec![];
    if WIN { for b in [std::env::var("ProgramFiles").unwrap_or("C:/Program Files".into()), std::env::var("ProgramData").unwrap_or("C:/ProgramData".into())] { if let Ok(r) = fs::read_dir(&b) { for e in r.flatten() { let p = e.path(); let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase(); if n.contains(s.name) || n.contains("blender foundation") && s.name == "blender" { v.push(p.join(&f)); v.push(p.join("program").join(&f)); if let Ok(r) = fs::read_dir(&p) { for e in r.flatten() { v.push(e.path().join(&f)) } } } } } } }
    else { for d in ["/usr/bin", "/usr/local/bin", "/snap/bin", "/opt"] { v.push(Path::new(d).join(&f)) } }
    v
}
/// Where the program of an engine is, and which version: the setting ZURVAN_NAME, the one added here, then the system.
pub fn locate(n: &str) -> Result<(PathBuf, String), String> {
    let s = spec(n)?;
    if let Ok(p) = std::env::var(format!("ZURVAN_{}", n.to_uppercase())) { return Ok((p.into(), "set by ZURVAN_".to_string() + &n.to_uppercase())) }
    if let Some(c) = current(n) { if let Some(p) = c["path"].as_str() { if Path::new(p).exists() { return Ok((p.into(), c["version"].as_str().unwrap_or("").into())) } } }
    if let Some(p) = on_path(&exe(s.exe[0])).or_else(|| usual(s).into_iter().find(|p| p.is_file())) { return Ok((p, "of the system".into())) }
    Err(format!("{n} is not here: `zurvan engine add {n}`{}", if let From::System(u) = s.from { format!(" cannot fetch it; install it from {u}") } else { String::new() }))
}

#[cfg(feature = "full")] fn get(url: &str) -> Result<String, String> { RT.block_on(async { let r = WEB.get(url).header("user-agent", "zurvan-engine").send().await.map_err(|_| format!("{url}: no answer"))?; if !r.status().is_success() { return Err(format!("{url}: {}", r.status())) } r.text().await.map_err(|e| e.to_string()) }) }
#[cfg(feature = "full")] /// What the maker offers now: version, address of the file, its sum ("sha256:..." or "sha512:...") or the address of the sum.
struct Offer { version: String, url: String, sum: String }
#[cfg(feature = "full")] fn newest(s: &Spec, series: Option<&str>) -> Result<Offer, String> {
    let os = if WIN { "windows" } else { "linux" };
    match &s.from {
        From::Blender => {
            // the newest version of the series that is installed, so that an update does not change the way scenes look; `--latest` takes the newest series
            let idx = get("https://download.blender.org/release/")?; let mut series_all: Vec<(u32, u32)> = regex::Regex::new(r"Blender(\d+)\.(\d+)/").unwrap().captures_iter(&idx).filter_map(|c| Some((c[1].parse().ok()?, c[2].parse().ok()?))).collect(); series_all.sort(); series_all.dedup();
            let (a, b) = match series.and_then(|v| { let mut p = v.split('.'); Some((p.next()?.parse().ok()?, p.next()?.parse().ok()?)) }) { Some(x) => x, None => *series_all.last().ok_or("no versions of Blender")? };
            let page = get(&format!("https://download.blender.org/release/Blender{a}.{b}/"))?; let file = if WIN { "windows-x64\\.zip" } else { "linux-x64\\.tar\\.xz" };
            let mut v: Vec<(u32, String)> = regex::Regex::new(&format!(r#"href="(blender-{a}\.{b}\.(\d+)-{file})""#)).unwrap().captures_iter(&page).filter_map(|c| Some((c[2].parse().ok()?, c[1].to_string()))).collect(); v.sort(); let (z, f) = v.pop().ok_or("no file of Blender for this system")?;
            let version = format!("{a}.{b}.{z}"); let base = format!("https://download.blender.org/release/Blender{a}.{b}/");
            let sums = get(&format!("{base}blender-{version}.sha256"))?; let sum = sums.lines().find(|l| l.ends_with(&f)).and_then(|l| l.split_whitespace().next()).ok_or("Blender gives no sum for this file")?;
            Ok(Offer { version, url: format!("{base}{f}"), sum: format!("sha256:{sum}") })
        }
        From::Ffmpeg => if WIN {
            let version = get("https://www.gyan.dev/ffmpeg/builds/release-version")?.trim().to_string(); let sum = get("https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip.sha256")?.split_whitespace().next().unwrap_or("").to_string();
            Ok(Offer { version, url: "https://www.gyan.dev/ffmpeg/builds/ffmpeg-release-essentials.zip".into(), sum: format!("sha256:{sum}") })
        } else {
            let sum = get("https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz.md5")?.split_whitespace().next().unwrap_or("").to_string(); let readme = get("https://johnvansickle.com/ffmpeg/").unwrap_or_default(); let version = regex::Regex::new(r"release: ([\d.]+)").unwrap().captures(&readme).map_or("release".into(), |c| c[1].to_string());
            Ok(Offer { version, url: "https://johnvansickle.com/ffmpeg/releases/ffmpeg-release-amd64-static.tar.xz".into(), sum: format!("md5:{sum}") })
        },
        From::Github { repo, win, linux } => {
            let rs: J = serde_json::from_str(&get(&format!("https://api.github.com/repos/{repo}/releases?per_page=20"))?).map_err(|e| e.to_string())?; let pat = regex::Regex::new(if WIN { win } else { linux }).unwrap();
            // the newest that has the file: some makers publish their programs only with builds they call pre-releases; the patterns keep test versions out
            for r in rs.as_array().into_iter().flatten().filter(|r| r["draft"] != true) { if let Some(a) = r["assets"].as_array().into_iter().flatten().find(|a| a["name"].as_str().is_some_and(|n| pat.is_match(n))) {
                return Ok(Offer { version: r["tag_name"].as_str().unwrap_or("").trim_start_matches('v').into(), url: a["browser_download_url"].as_str().unwrap_or("").into(), sum: a["digest"].as_str().unwrap_or("").into() }) } }
            Err(format!("{repo} has no file for {os}"))
        }
        From::Npm(p) => { let d: J = serde_json::from_str(&get(&format!("https://registry.npmjs.org/{p}/latest"))?).map_err(|e| e.to_string())?; Ok(Offer { version: d["version"].as_str().unwrap_or("").into(), url: d["dist"]["tarball"].as_str().unwrap_or("").into(), sum: d["dist"]["integrity"].as_str().unwrap_or("").replace("sha512-", "sha512b64:") }) }
        From::System(u) => Err(format!("{} is not fetched by Zurvan; install it from {u}, then `zurvan engine add {} --from PATH`", s.name, s.name)),
    }
}
#[cfg(feature = "full")] /// Downloads into a file and checks the sum while it comes; nothing is kept when it does not fit.
fn fetch(o: &Offer, to: &Path, say: &dyn Fn(&str)) -> Result<(), String> {
    if o.sum.is_empty() || o.sum.ends_with(':') { return Err(format!("{}: the maker gives no sum, so it is not taken", o.url)) }
    let tmp = to.with_extension("part"); let mut f = fs::File::create(&tmp).map_err(|e| e.to_string())?; let (mut a, mut b, mut c) = (sha2::Sha256::new(), sha2::Sha512::new(), md5::Md5::new()); let mut n = 0u64; let mut last = 0u64;
    let r = RT.block_on(async { let mut r = WEB.get(&o.url).header("user-agent", "zurvan-engine").timeout(std::time::Duration::from_secs(3600)).send().await.map_err(|_| format!("{}: no answer", o.url))?; if !r.status().is_success() { return Err(format!("{}: {}", o.url, r.status())) } let all = r.content_length().unwrap_or(0);
        while let Some(x) = r.chunk().await.map_err(|_| "the download broke off".to_string())? { f.write_all(&x).map_err(|e| e.to_string())?; a.update(&x); b.update(&x); c.update(&x); n += x.len() as u64; if n - last > 32 << 20 { last = n; say(&format!("{} of {} MB", n >> 20, all >> 20)) } } Ok(()) });
    drop(f); if let Err(e) = r { let _ = fs::remove_file(&tmp); return Err(e) }
    let hex = |d: &[u8]| d.iter().map(|x| format!("{x:02x}")).collect::<String>(); let (k, want) = o.sum.split_once(':').unwrap_or(("", ""));
    let got = match k { "sha256" => hex(&a.finalize()), "sha512" => hex(&b.finalize()), "sha512b64" => crate::native::b64(&b.finalize()), "md5" => hex(&c.finalize()), _ => String::new() };
    if got.is_empty() || !got.eq_ignore_ascii_case(want) { let _ = fs::remove_file(&tmp); return Err(format!("{}: the sum is not the one the maker gives; nothing was kept", o.url)) }
    fs::rename(&tmp, to).map_err(|e| e.to_string())
}
#[cfg(feature = "full")] fn find(dir: &Path, name: &str) -> Option<PathBuf> {
    let want = exe(name); let mut todo = vec![dir.to_path_buf()];
    while let Some(d) = todo.pop() { for e in fs::read_dir(&d).ok()?.flatten() { let p = e.path(); if p.is_dir() { todo.push(p) } else { let f = p.file_name()?.to_string_lossy().into_owned(); let rel = p.strip_prefix(dir).ok()?.to_string_lossy().replace('\\', "/");
        if f == want || rel.ends_with(&want) && want.contains('/') || name.ends_with('_') && f.starts_with(name) || name == "Godot_v" && f.starts_with("Godot_v") && (f.ends_with(".exe") && !f.contains("console") || !WIN && f.ends_with("x86_64")) { return Some(p) } } } }
    None
}
#[cfg(feature = "full")] /// Asks the program its version; an engine that does not answer is not used.
fn works(s: &Spec, p: &Path) -> Result<String, String> {
    if matches!(s.from, From::Npm(_)) { return if p.is_file() { Ok(String::new()) } else { Err("the file is missing".into()) } }
    let a: &[&str] = match s.name { "blender" => &["-b", "--factory-startup", "--version"], "ffmpeg" => &["-version"], "godot" => &["--version", "--headless"], "whisper" => &["--help"], _ => &["--version"] };
    let o = std::process::Command::new(p).args(a).stdin(std::process::Stdio::null()).output().map_err(|e| format!("{}: {e}", p.display()))?; let t = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
    if !o.status.success() && s.name != "whisper" { return Err(format!("{} does not start: {}", p.display(), t.lines().next().unwrap_or(""))) }
    Ok(t.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().chars().take(80).collect())
}
#[cfg(feature = "full")] fn choose(n: &str, path: &Path, version: &str, from: &str) -> Result<(), String> { let d = home()?.join(n); fs::create_dir_all(&d).map_err(|e| e.to_string())?; let t = d.join("current.new"); fs::write(&t, serde_json::json!({"path": path.to_string_lossy(), "version": version, "from": from}).to_string()).map_err(|e| e.to_string())?; fs::rename(t, d.join("current.json")).map_err(|e| e.to_string()) }
#[cfg(feature = "full")] /// Takes the newest version and makes it the one in use, only after it answered; the one before stays for going back.
fn install(s: &Spec, o: Offer, say: &dyn Fn(&str)) -> Result<String, String> {
    let d = home()?.join(s.name).join(&o.version); let ready = d.join(".ready");
    if !ready.exists() {
        let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).map_err(|e| e.to_string())?; let file = d.with_extension(o.url.rsplit('/').next().unwrap_or("x").rsplit_once('.').map_or("bin".into(), |x| x.1.to_string()));
        say(&format!("{} {} from {}", s.name, o.version, o.url.split('/').nth(2).unwrap_or(""))); fetch(&o, &file, say)?;
        // tar of the system unpacks zip, tar.gz and tar.xz on Windows 10 and later and on Linux
        let tar = if WIN { std::env::var("SystemRoot").map_or("tar".into(), |r| format!("{r}/System32/tar.exe")) } else { "tar".into() };
        let ok = std::process::Command::new(&tar).arg("-xf").arg(&file).arg("-C").arg(&d).status().map_err(|e| format!("tar: {e}"))?.success(); let _ = fs::remove_file(&file); if !ok { let _ = fs::remove_dir_all(&d); return Err("the archive could not be unpacked".into()) }
        fs::write(&ready, &o.version).map_err(|e| e.to_string())?;
    }
    let p = find(&d, s.exe[0]).ok_or(format!("{} is not in the archive", s.exe[0]))?; #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = fs::set_permissions(&p, fs::Permissions::from_mode(0o755)); }
    let said = works(s, &p)?; choose(s.name, &p, &o.version, &o.url)?;
    // older versions go, except the one before
    let mut old: Vec<PathBuf> = fs::read_dir(home()?.join(s.name)).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.is_dir() && *p != d).collect(); old.sort_by_key(|p| fs::metadata(p.join(".ready")).and_then(|m| m.modified()).ok()); while old.len() > 1 { let _ = fs::remove_dir_all(old.remove(0)); }
    Ok(format!("{} {} is in use: {}{}", s.name, o.version, p.display(), if said.is_empty() { String::new() } else { format!(" ({said})") }))
}
#[cfg(feature = "full")] pub fn main(what: &str, name: Option<&str>, from: Option<&str>, latest: bool, look: bool) -> Result<String, String> {
    let say = |m: &str| println!("  {m}");
    match (what, name) {
        ("list", _) => Ok(ALL.iter().map(|s| { let w = match locate(s.name) { Ok((p, v)) => format!("{} ({})", p.display(), if v.is_empty() { "here".into() } else { v }), Err(_) => "not here".into() }; format!("{:<12} {:<52} {w}", s.name, s.about) }).collect::<Vec<_>>().join("\n")),
        ("where", Some(n)) => locate(n).map(|x| x.0.to_string_lossy().into_owned()),
        ("add", Some(n)) => { let s = spec(n)?;
            if let Some(f) = from { let p = Path::new(f); let p = if p.is_dir() { find(p, s.exe[0]).ok_or(format!("{} is not in {f}", s.exe[0]))? } else { p.to_path_buf() }; let said = works(s, &p)?; let v = regex::Regex::new(r"\d+\.\d+(\.\d+)?").unwrap().find(&said).map_or(said.clone(), |m| m.as_str().to_string()); choose(n, &p, &v, "added by hand")?; return Ok(format!("{n} {v} is in use: {}", p.display())) }
            if !matches!(s.from, From::Npm(_)) && current(n).is_none() { if let Ok((p, v)) = locate(n) { return Ok(format!("{n} is already here: {} ({v}); `zurvan engine update {n}` takes the one of its maker", p.display())) } }
            install(s, newest(s, None)?, &say) }
        ("update", n) => { let mut out = vec![];
            for s in ALL.iter().filter(|s| n.is_none_or(|n| n == s.name) && !matches!(s.from, From::System(_))) {
                if n.is_none() && current(s.name).is_none() { continue }
                let have = current(s.name).and_then(|c| c["version"].as_str().map(String::from)).unwrap_or_default(); let series = if latest || have.is_empty() { None } else { Some(have.as_str()) };
                let r = newest(s, series).and_then(|o| if o.version == have { Ok(format!("{} {have} is the newest", s.name)) } else if look { Ok(format!("{} {} is there (in use: {})", s.name, o.version, if have.is_empty() { "none" } else { &have })) } else { install(s, o, &say) });
                out.push(r.unwrap_or_else(|e| format!("{}: {e}", s.name)));
            }
            if out.is_empty() { Ok("no engine was added here yet; `zurvan engine add NAME`".into()) } else { Ok(out.join("\n")) } }
        _ => Err("zurvan engine list | where NAME | add NAME [--from PATH] | update [NAME] [--check] [--latest]".into()),
    }
}

/// `engine:NAME` as the program of `Process.run`: the one chosen for this computer, or the name, for the system to find.
/// `engine:ffmpeg/ffprobe` is another program that comes with the engine, beside the first one.
pub fn program(p: &str) -> String {
    let Some(n) = p.strip_prefix("engine:") else { return p.to_string() }; let (n, tool) = n.split_once('/').unwrap_or((n, ""));
    match locate(n) { Ok((at, _)) if tool.is_empty() => at.to_string_lossy().into_owned(), Ok((at, _)) => at.with_file_name(exe(tool)).to_string_lossy().into_owned(), Err(_) => exe(if tool.is_empty() { n } else { tool }) }
}
