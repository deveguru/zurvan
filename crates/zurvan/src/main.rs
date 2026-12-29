use std::{io::Write, path::{Path, PathBuf}, process::exit};
use zurvan::{image, ir::IProg, run::{self, Engine, Loaded}};

const HELP: &str = "Zurvan - the programming language for agents and the modern web. By Guru DragonBlood, https://zurvan.guru

  zurvan new NAME              start a project
  zurvan new NAME --with blog,shop [--lang fa] [--url https://...]   a whole site from pieces; `zurvan with` lists them
  zurvan with NAME [--at DIR]  add a piece to a site
  zurvan run [PATH] [ARGS]     run a file or project
  zurvan check [PATH]          find mistakes without running
  zurvan test [PATH]           run the tests; unchanged tests are skipped
      --only TEXT  --runs N  --seed N  --no-cache  --both (compare both engines)
  zurvan build [PATH] -o FILE  make one program file that needs nothing else
      --target linux|windows   also from the other system
      --target web             a page: -o is the folder
  zurvan service add PATH [--port N]   keep a site running on a Linux server; also list, log, stop, start,
                               restart, backup, daily, restore, remove, and address NAME DOMAIN (a file for nginx)
  zurvan service plan NAME daily 03:30 /works/clean   at this time the server asks the site for this address; `works` lists them
  zurvan service online NAME DOMAIN --agree   its domain with https; the certificate comes and is renewed by itself
  zurvan panel [--lang fa]     a control panel for this server; `zurvan panel remove` takes it away
  zurvan hardware              what this computer can do, and what Zurvan makes of it
  zurvan deploy [PATH] --to NAME   put it on a cPanel host (~/.zurvan/hosts.json)
  zurvan add NAME              add a package: a name, github:owner/repo, an https address or a folder
      --allow Http,Db          what it may touch; it says itself what it asks for
  zurvan remove NAME, zurvan packages       take one out, or show all and what they may touch
  zurvan pack [PATH] -o FILE   make a package of this project for others
  zurvan mcp                   the compiler as a tool server for coding agents (--allow-run: also run programs)
  zurvan fmt [PATH]            tidy the code (--check: only look)
  zurvan update                get the newest version (--check: only look)
  zurvan engine [list]         open engines: Blender, ffmpeg, Godot, llama.cpp, whisper.cpp, pandoc, three.js
      add NAME [--from PATH], update [NAME] [--check] [--latest], where NAME
  zurvan show [PATH] [FUNCTION] [-o FILE]   what the compiler makes of a function
  zurvan guide [WORD]          the language in one page, or the part about a word
  zurvan version

  --json    messages for tools and agents     --vm    use the reference engine
  PATH is a .zur file or a folder; without it, the current folder.";
/// The program file for `target`: the matching runtime with the machine code at its end.
fn pack(p: IProg, target: &str) -> Vec<u8> {
    let me = std::env::current_exe().unwrap(); let own = if cfg!(windows) { "windows" } else { "linux" }; if !["linux", "windows"].contains(&target) { die(format!("unknown target {target}; there are linux, windows and web")) }
    let mine = std::fs::read(&me).unwrap_or_else(|e| die(e.to_string())); if let Some(b) = image::lean(&mine, target == "windows", &p) { return b.unwrap_or_else(|e| die(e)) }
    let b = if target == own { mine } else { let base = me.with_file_name(if target == "linux" { "zurvan-linux-x64" } else { "zurvan-windows-x64.exe" }); std::fs::read(&base).unwrap_or_else(|_| die(format!("{} is missing; it comes with the full download", base.display()))) };
    image::write(image::alone(b), p).unwrap_or_else(|e| die(e))
}
fn die(m: String) -> ! { eprintln!("error: {m}"); exit(2) }

#[global_allocator] static ALLOC: zurvan::memory::Alloc = zurvan::memory::Alloc;
fn main() {
    zurvan::memory::pieces(false);
    if let Err(e) = zurvan::cgi::load_env() { eprintln!("error: {e}"); if zurvan::cgi::is_cgi() { zurvan::cgi::write(500, &[], b"internal error") } exit(2) }
    if zurvan::cgi::is_cgi() { match zurvan::cgi::read() { Ok(r) => { if zurvan::cgi::forward(&r).is_some() { return } *zurvan::svc::PENDING.lock().unwrap() = Some(r) } Err(_) => { zurvan::cgi::write(413, &[], b"too large"); return } } }
    if let Some(p) = std::env::current_exe().ok().or_else(|| std::env::args_os().next().map(PathBuf::from)).and_then(|p| image::read(&p)) { exit(run::main(&p.unwrap_or_else(|e| die(e)), std::env::args().skip(1).collect())) }
    let mut a: Vec<String> = std::env::args().skip(1).collect(); let cmd = if a.is_empty() { "help".into() } else { a.remove(0) };
    let mut flag = |n: &str, val: bool| -> Option<String> { let end = if cmd == "run" { a.iter().position(|x| !x.starts_with("--")).unwrap_or(a.len()) } else { a.len() }; let i = a[..end].iter().position(|x| x == n)?; a.remove(i); if val { if i >= a.len() { die(format!("{n} needs a value")) } Some(a.remove(i)) } else { Some(String::new()) } };
    let json = flag("--json", false).is_some(); let vm = flag("--vm", false).is_some(); let engine = if vm { Engine::Vm } else { Engine::Jit };
    let load = |p: &str| -> IProg {
        let src = run::sources(Path::new(p)).unwrap_or_else(|e| die(e));
        let packs = zurvan::project::packs(Path::new(p)).unwrap_or_else(|e| die(e));
        run::compile_with(src, &packs).unwrap_or_else(|(f, e)| { if json { println!("{}", serde_json::json!({"ok": false, "errors": e.iter().map(|d| f.json(d)).collect::<Vec<_>>()})) } else { for d in &e { eprintln!("{}\n", f.show(d)) } eprintln!("{} mistake(s) found", e.len()) } exit(1) })
    };
    match cmd.as_str() {
        "run" => { let p = if a.is_empty() { ".".into() } else { a.remove(0) }; let l = Loaded::new(load(&p), engine).unwrap_or_else(|e| die(e)); exit(run::main(&l, a)) }
        "check" => { let p = load(a.first().map_or(".", |s| s)); if json { println!("{}", serde_json::json!({"ok": true, "errors": []})) } else { println!("no mistakes, {} function(s)", p.fns.len()) } }
        "test" => {
            let (only, runs, seed, nc, both) = (flag("--only", true), flag("--runs", true).map_or(100, |v| v.parse().unwrap_or_else(|_| die("--runs needs a number".into()))), flag("--seed", true).map_or(0, |v| v.parse().unwrap_or_else(|_| die("--seed needs a number".into()))), flag("--no-cache", false).is_some(), flag("--both", false).is_some());
            let p = load(a.first().map_or(".", |s| s)); // tasks that were given up may still look at their program for a moment, so it is never freed
            let keep = |l: Loaded| -> &'static Loaded { Box::leak(Box::new(l)) }; let l = keep(Loaded::new(p.clone(), engine).unwrap_or_else(|e| die(e))); let t0 = std::time::Instant::now(); let mut r = run::tests(l, only.as_deref(), runs, seed, !nc && !both && !vm);
            if both { let v = run::tests(keep(Loaded::new(p, Engine::Vm).unwrap()), only.as_deref(), runs, seed, false); for (x, y) in r.iter_mut().zip(v) { if x.ok != y.ok || x.msg != y.msg || x.output != y.output { x.ok = false; x.msg = format!("the engines disagree\n    fast: {} {}\n    reference: {} {}", x.msg, x.output, y.msg, y.output) } } }
            let bad = r.iter().filter(|t| !t.ok).count();
            if json { println!("{}", serde_json::json!({"ok": bad == 0, "tests": r.iter().map(|t| serde_json::json!({"name": t.name, "at": t.at, "ok": t.ok, "message": t.msg, "output": t.output, "cached": t.cached})).collect::<Vec<_>>()})) }
            else { for t in &r { if !t.ok { println!("FAILED  {}  ({})\n    {}", t.name, t.at, t.msg); if !t.output.is_empty() { println!("    printed: {}", t.output.trim_end().replace('\n', "\n             ")) } } } println!("{} passed, {bad} failed, {} unchanged, {:.0?}", r.iter().filter(|t| t.ok && !t.cached).count(), r.iter().filter(|t| t.cached).count(), t0.elapsed()) }
            exit((bad > 0) as i32)
        }
        "build" => {
            let out = flag("-o", true); let target = flag("--target", true).unwrap_or(if cfg!(windows) { "windows".into() } else { "linux".into() }); let tests = flag("--tests", false).is_some(); let src = a.first().map_or(".".to_string(), |s| s.clone()); let p = load(&src);
            if target == "web" { let d = PathBuf::from(out.unwrap_or("web".into())); let t = Path::new(&src).canonicalize().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or("app".into()); if p.main.is_none() && !tests { die("there is no `fn main()`".into()) } let libs = zurvan::npm::page(Path::new(&src), &d).unwrap_or_else(|e| die(e)); let (n, z) = zurvan::page::write(p, &d, &t, tests, &libs).unwrap_or_else(|e| die(e)); println!("{} ({:.0} KB, packed {:.0} KB)", d.join("index.html").display(), n as f64 / 1e3, z as f64 / 1e3); return }
            if p.main.is_none() { die("there is no `fn main()`".into()) }
            let b = pack(p, &target);
            let mut o = PathBuf::from(out.unwrap_or_else(|| Path::new(&src).file_stem().map_or("app".into(), |s| s.to_string_lossy().into_owned()))); if target == "windows" && o.extension().is_none() { o.set_extension("exe"); }
            std::fs::File::create(&o).and_then(|mut f| f.write_all(&b)).unwrap_or_else(|e| die(format!("{}: {e}", o.display()))); #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&o, std::fs::Permissions::from_mode(0o755)); }
            println!("{} ({:.1} MB, {target})", o.display(), b.len() as f64 / 1e6)
        }
        "deploy" => {
            let to = flag("--to", true).unwrap_or_else(|| die("where to? `zurvan deploy --to NAME`".into())); let at = PathBuf::from(a.first().map_or(".", |s| s)); let p = load(&at.to_string_lossy()); if p.main.is_none() { die("there is no `fn main()`".into()) } let files = if at.is_dir() { Some(at.join("static")) } else { None };
            match zurvan::deploy::deploy(pack(p, "linux"), files.as_deref(), &to, &|m| println!("  {m}")) { Ok(m) => println!("{m}"), Err(e) => die(e) }
        }
        "mcp" => zurvan::mcp::serve(flag("--allow-run", false).is_some()),
        "add" | "remove" | "packages" | "pack" => {
            use zurvan::project as pr; let allow: Vec<String> = flag("--allow", true).map_or(vec![], |v| v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()); let at = flag("--in", true).unwrap_or(".".into()); let at = Path::new(&at); let out = flag("-o", true); let name = a.first().cloned();
            let r = match (cmd.as_str(), name) { ("add", Some(n)) if n.starts_with("npm:") => zurvan::npm::add(at, &n[4..]), ("remove", Some(n)) if n.starts_with("npm:") => zurvan::npm::remove(at, &n[4..]), ("add", Some(n)) => pr::add(at, &n, &allow), ("remove", Some(n)) => pr::remove(at, &n), ("add" | "remove", None) => Err(format!("which package? `zurvan {cmd} ali/shop`")), ("pack", n) => pr::make(n.as_deref().map_or(at, Path::new), out.as_deref()), _ => pr::show(at) }; println!("{}", r.unwrap_or_else(|e| die(e)))
        }
        "show" => { // what the compiler makes of a function
            let bin = flag("-o", true); let mut p = load(a.first().map_or(".", |s| s)); let w = a.get(1).cloned(); zurvan::opt::optimize(&mut p); let k = zurvan::opt::used(&p); let c = zurvan::x64::compile(&p, &k).unwrap_or_else(|e| die(e)); let mut out = String::new();
            for (i, f) in p.fns.iter().enumerate() { if !k[i] || w.as_ref().is_some_and(|w| *w != f.name) { continue } let start = c.at[i] as usize; let end = c.at.iter().filter(|a| **a != zurvan::x64::NONE && **a as usize > start).min().map_or(c.bytes.len(), |a| *a as usize); out += &format!("{} (function {i}, {} registers, {} bytes)\n", f.name, f.regs, end - start); for (b, c) in f.blocks.iter().enumerate() { out += &format!("  {b}:\n"); for x in c { out += &format!("    {x:?}\n") } } if let Some(o) = &bin { std::fs::write(o, &c.bytes[start..end]).unwrap_or_else(|e| die(e.to_string())) } }
            print!("{out}")
        }
        "fmt" => {
            let look = flag("--check", false).is_some(); let mut n = 0; let src = run::sources(Path::new(a.first().map_or(".", |s| s))).unwrap_or_else(|e| die(e)); let mut bad = 0;
            for (f, s) in src { match zurvan::fmt::format(&s) { Ok(o) if o == s => {} Ok(o) => { n += 1; println!("{f}"); if !look { std::fs::write(&f, o).unwrap_or_else(|e| die(format!("{f}: {e}"))) } } Err(d) => { bad += 1; eprintln!("{}\n", zurvan::diag::Files::new(vec![(f, s)]).show(&d)) } } }
            println!("{n} file(s) {}", if look { "are not tidy" } else { "changed" }); exit((bad > 0 || look && n > 0) as i32)
        }
        "engine" => { let from = flag("--from", true); let latest = flag("--latest", false).is_some(); let look = flag("--check", false).is_some(); let what = if a.is_empty() { "list".to_string() } else { a.remove(0) }; match zurvan::engine::main(&what, a.first().map(|s| s.as_str()), from.as_deref(), latest, look) { Ok(m) => println!("{m}"), Err(e) => die(e) } }
        "update" => match zurvan::update::update(flag("--check", false).is_some()) { Ok(m) => println!("{m}"), Err(e) => die(e) },
        "bundle" => { // for making a release: puts the small runtimes for Linux and Windows behind the compiler itself
            if a.len() != 5 { die("zurvan bundle FILE SMALL-LINUX SMALL-WINDOWS MICRO-LINUX LITE-LINUX".into()) } let r = |p: &str| std::fs::read(p).unwrap_or_else(|e| die(format!("{p}: {e}"))); let b = image::bundle(r(&a[0]), [&r(&a[1]), &r(&a[2]), &r(&a[3]), &r(&a[4])]); std::fs::write(&a[0], &b).unwrap_or_else(|e| die(e.to_string())); println!("{} ({:.1} MB)", a[0], b.len() as f64 / 1e6)
        }
        "gate" => { // what the service of `zurvan service online` runs
            let mut p = |n: &str, d: u16| flag(n, true).map_or(d, |v| v.parse().unwrap_or_else(|_| die(format!("{n} needs a number")))); let (low, high) = (p("--http", 80), p("--https", 443)); if a.len() != 2 { die("zurvan gate LIST FOLDER".into()) } if let Err(e) = zurvan::gate::main(PathBuf::from(&a[0]), PathBuf::from(&a[1]), low, high) { die(e) }
        }
        "hardware" => { let s = zurvan::hardware::look(); let p = zurvan::hardware::plan(&s); if json { println!("{:#}", zurvan::hardware::json(&s, &p)) } else { println!("{}", zurvan::hardware::show(&s, &p)) } }
        "service" => {
            use zurvan::service as v; let port = flag("--port", true).map(|p| p.parse::<u16>().unwrap_or_else(|_| die("--port needs a number".into()))); let named = flag("--name", true); let mail = flag("--mail", true).unwrap_or_default(); let agree = flag("--agree", false).is_some(); let authority = flag("--authority", true); let what: String = if a.is_empty() { "list".into() } else { a.remove(0) }; if !cfg!(target_os = "linux") { die("services are for Linux servers; here use `zurvan run`".into()) }
            let one = || a.first().cloned().unwrap_or_else(|| die(format!("which one? `zurvan service {what} NAME`")));
            let r = match what.as_str() {
                "helper" => v::helper().map(|_| String::new()), "inside" => { if let Err(e) = zurvan::jail::inside(&one(), a.get(1).map_or("", |s| s)) { eprintln!("{e}"); std::process::exit(1) } return } "list" => Ok(v::list()), "add" => { let at = one(); let n = named.unwrap_or_else(|| Path::new(&at).canonicalize().ok().and_then(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned())).unwrap_or_default()); let p = load(&at); if p.main.is_none() { die("there is no `fn main()`".into()) } v::add(&n, &pack(p, "linux"), port) }
                "start" | "stop" | "restart" => v::turn(&one(), &what), "log" => v::log(&one(), 100), "remove" => v::remove(&one()), "backup" => if a.first().is_some_and(|x| x == "--all") { v::backup_all() } else { v::backup(&one()) }, "daily" => v::daily(a.first().is_none_or(|x| x != "off")), "restore" => v::restore(&one(), a.get(1).map(|s| s.as_str())), "address" => v::address(&one(), a.get(1).map_or("", |s| s)),
                "online" => { let n = one(); v::online(&n, &a[1..], &mail, agree, authority) } "offline" => v::offline(&one()),
                "plan" => { let n = one(); let k = a.len(); if k < 3 { die("for example: zurvan service plan shop daily 03:30 /works/clean".into()) } v::plan(&n, &a[1..k - 1].join(" "), &a[k - 1]) } "works" => v::jobs(&one()), "unplan" => v::unplan(&one(), a.get(1).map_or("", |s| s)), "now" => v::do_now(&one(), a.get(1).map_or("", |s| s)), "knock" => v::knock(&one(), a.get(1).map_or("", |s| s)),
                x => Err(format!("unknown: {x}; there are list, add, online, offline, start, stop, restart, log, backup [--all], daily [off], restore, plan, works, now, unplan, address, remove")),
            }; match r { Ok(m) => println!("{m}"), Err(e) => die(e) }
        }
        "panel" => { let port = flag("--port", true).and_then(|p| p.parse().ok()); let lang = flag("--lang", true).unwrap_or("en".into()); let own = flag("--program", true); let r = if a.first().is_some_and(|x| x == "remove") { zurvan::service::panel_off() } else if !cfg!(target_os = "linux") { Err("the control panel is for Linux servers".into()) } else { /* a panel of your own, made from the piece `server` */ let p = match own { Some(d) => load(&d), None => zurvan::front::compile(zurvan::start::panel(&lang)).unwrap_or_else(|(f, e)| die(f.show(&e[0]))) }; zurvan::service::panel(&pack(p, "linux"), port) }; match r { Ok(m) => println!("{m}"), Err(e) => die(e) } }
        "with" => { let at = flag("--at", true).unwrap_or(".".into()); let ask: Vec<String> = a.iter().flat_map(|x| x.split(',')).map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(); if ask.is_empty() { println!("{}", zurvan::start::list()); return } match zurvan::start::with(Path::new(&at), &ask) { Ok(m) => println!("{m}"), Err(e) => die(e) } }
        "new" => { let lang = flag("--lang", true).unwrap_or("en".into()); let url = flag("--url", true).unwrap_or_default(); if let Some(w) = flag("--with", true) { let Some(n) = a.first() else { die("a name is needed: zurvan new shop --with shop,blog".into()) }; let ask: Vec<String> = w.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty() && x != "page").collect(); match zurvan::start::site(Path::new(n), &ask, &lang, &url) { Ok(m) => println!("{m}"), Err(e) => die(e) } return }
            let Some(n) = a.first() else { die("a name is needed: zurvan new hello".into()) }; let d = Path::new(n); if d.exists() { die(format!("{n} already exists")) } std::fs::create_dir_all(d).and_then(|_| std::fs::write(d.join("main.zur"), "fn greet(name: str) -> str { \"Hello, {name}!\" }\n\nfn main() { print(greet(\"Zurvan\")) }\n\ntest \"greets by name\" {\n    assert greet(\"Guru\") == \"Hello, Guru!\"\n}\n")).unwrap_or_else(|e| die(e.to_string())); println!("{n}/main.zur is ready: cd {n}, then `zurvan run` and `zurvan test`") }
        "guide" => { // the same page that is in the repository; a word shows only the parts that have it
            let g = include_str!("../../../docs/guide.md"); let Some(w) = a.first() else { println!("{g}"); return }; let w = w.to_lowercase(); let parts: Vec<&str> = g.split("\n## ").skip(1).collect(); let hit: Vec<&&str> = parts.iter().filter(|p| p.lines().next().unwrap_or("").to_lowercase().contains(&w)).collect();
            let hit = if hit.is_empty() { parts.iter().filter(|p| p.to_lowercase().contains(&w)).collect() } else { hit }; if hit.is_empty() { die(format!("nothing about `{w}`; the parts are: {}", parts.iter().map(|p| p.lines().next().unwrap_or("")).collect::<Vec<_>>().join(", "))) } for p in hit { println!("## {}\n", p.trim_end()) }
        }
        "version" | "--version" => println!("zurvan {}", env!("CARGO_PKG_VERSION")), "help" | "--help" => println!("{HELP}"), c => die(format!("unknown command `{c}`, see `zurvan help`")),
    }
}
