//! What root must do with the files of a site is done here by a child that has given root away first. A site can put a link to any
//! place into its folder; whoever follows it as root reads or overwrites files of the whole server. This child sees the folder of
//! the site as the whole disk (chroot) and has the rights of that site only, so a link leads nowhere.
use serde_json::Value as J; #[cfg(any(unix, test))] use serde_json::json;
use std::{path::Path, process::{Command, Stdio}}; #[cfg(any(unix, test))] use std::fs; #[cfg(any(unix, test))] use std::path::PathBuf;
/// Starts the child for the folder `dir`. What it reads and writes is handed to it open.
pub fn run(dir: &Path, work: &str, from: Stdio, to: Stdio) -> Result<Vec<u8>, String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?; let o = Command::new(me).args(["service", "inside"]).arg(dir).arg(work).env_clear().stdin(from).stdout(to).stderr(Stdio::piped()).output().map_err(|e| e.to_string())?;
    if o.status.success() { Ok(o.stdout) } else { let t = String::from_utf8_lossy(&o.stderr).trim().to_string(); Err(if t.is_empty() { "it took too long or was stopped".into() } else { t }) }
}
/// Gives root away for good. After this the folder is `/`.
#[cfg(unix)] fn enter(dir: &Path) -> Result<(), String> {
    use std::os::unix::{ffi::OsStrExt, fs::MetadataExt}; let m = fs::symlink_metadata(dir).map_err(|e| format!("{}: {e}", dir.display()))?; if !m.is_dir() || m.uid() == 0 || m.gid() == 0 { return Err(format!("{} is no folder of a site", dir.display())) }
    let p = std::ffi::CString::new(dir.as_os_str().as_bytes()).map_err(|_| "no such folder")?; let (u, g) = (m.uid(), m.gid()); let bad = |what: &str| format!("{what}: {}; run it as root", std::io::Error::last_os_error());
    unsafe {
        if libc::chroot(p.as_ptr()) != 0 || libc::chdir(c"/".as_ptr()) != 0 { return Err(bad("chroot")) }
        if libc::setgroups(0, std::ptr::null()) != 0 || libc::setgid(g) != 0 || libc::setuid(u) != 0 { return Err(bad("setuid")) }
        if libc::geteuid() != u || libc::getuid() != u || libc::getegid() != g || libc::setuid(0) == 0 { return Err("root could not be given away".into()) }
        libc::umask(0o077); libc::alarm(900);
    } Ok(())
}
#[cfg(unix)] pub fn inside(dir: &str, work: &str) -> Result<(), String> {
    enter(Path::new(dir))?; let e = |e: std::io::Error| e.to_string(); let db = Path::new("/site.db"); let side = PathBuf::from(format!("/.zurvan-{}.db", std::process::id())); let clean = || { for x in ["", "-journal", "-wal", "-shm"] { let _ = fs::remove_file(format!("{}{x}", side.display())); } };
    let r = match work {
        "backup" => copy(db, &side).and_then(|_| { let mut f = fs::File::open(&side).map_err(e)?; std::io::copy(&mut f, &mut std::io::stdout()).map(|_| ()).map_err(e) }),
        // checked before it takes the place of the old one
        "restore" => (|| { { let mut f = fs::File::create_new(&side).map_err(e)?; std::io::copy(&mut std::io::stdin().lock(), &mut f).map_err(e)?; f.sync_all().map_err(e)?; } sound(&side)?; for x in ["-wal", "-shm", "-journal"] { let _ = fs::remove_file(format!("{}{x}", db.display())); } fs::rename(&side, db).map_err(e) })(),
        "ask" => (|| { use std::io::{BufRead, Read, Write}; unsafe { libc::alarm(60); } let mut i = std::io::stdin().lock(); let mut t = String::new(); i.read_line(&mut t).map_err(e)?; let q = serde_json::from_str(&t).map_err(|_| "this is no request")?; let mut b = vec![]; i.read_to_end(&mut b).map_err(e)?; let (a, b) = answer(Path::new("/"), &q, &b)?; let mut o = std::io::stdout().lock(); writeln!(o, "{a}").and_then(|_| o.write_all(&b)).map_err(e) })(),
        _ => Err("there is no such work".into()),
    }; clean(); r
}
/// A question with bytes to it, and an answer with bytes to it, about the folder of a site.
pub fn ask(dir: &Path, q: &J, body: Vec<u8>) -> Result<(J, Vec<u8>), String> {
    use std::io::Write; let me = std::env::current_exe().map_err(|e| e.to_string())?; let mut c = Command::new(me).args(["service", "inside"]).arg(dir).arg("ask").env_clear().stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
    let mut i = c.stdin.take().unwrap(); let line = format!("{q}\n"); let t = std::thread::spawn(move || { let _ = i.write_all(line.as_bytes()).and_then(|_| i.write_all(&body)); }); let o = c.wait_with_output().map_err(|e| e.to_string())?; let _ = t.join();
    if !o.status.success() { let t = String::from_utf8_lossy(&o.stderr).trim().to_string(); return Err(if t.is_empty() { "it took too long or was stopped".into() } else { t }) }
    let at = o.stdout.iter().position(|b| *b == b'\n').ok_or("no answer")?; Ok((serde_json::from_slice(&o.stdout[..at]).map_err(|e| e.to_string())?, o.stdout[at + 1..].to_vec()))
}
/// The largest file that goes through the panel.
pub const MOST: usize = 16 << 20;
/// A path inside of `root`, never above it.
#[cfg(any(unix, test))] fn place(root: &Path, p: &str) -> Result<PathBuf, String> { use std::path::Component as C; if p.len() > 1000 || p.contains('\\') || p.chars().any(char::is_control) { return Err("this is no path".into()) } let mut o = root.to_path_buf(); for c in Path::new(p).components() { match c { C::Normal(x) => o.push(x), C::RootDir | C::CurDir => {} _ => return Err("this path leaves the folder".into()) } } Ok(o) }
/// The database in use: whoever changes it as a file loses data.
#[cfg(any(unix, test))] fn free(root: &Path, p: &str) -> Result<PathBuf, String> { let f = place(root, p)?; if f == root { return Err("this is the folder itself".into()) } let first = f.strip_prefix(root).unwrap().components().next().unwrap().as_os_str().to_string_lossy().to_lowercase(); if first.starts_with("site.db") || first.starts_with(".zurvan-") { return Err("the database in use is no ordinary file; make a backup of it instead".into()) } Ok(f) }
/// The works on files and on the database. `root` is `/` in the child.
#[cfg(any(unix, test))] fn answer(root: &Path, q: &J, body: &[u8]) -> Result<(J, Vec<u8>), String> {
    let s = |k: &str| q[k].as_str().unwrap_or(""); let e = |e: std::io::Error| if e.kind() == std::io::ErrorKind::NotFound { "there is no such file or folder".to_string() } else { e.to_string() }; let path = s("path"); let ms = |m: &fs::Metadata| m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as u64); let done = || Ok((json!({}), vec![]));
    match s("do") {
        "files" => { let mut v = vec![]; for x in fs::read_dir(place(root, path)?).map_err(e)?.flatten() { let Ok(name) = x.file_name().into_string() else { continue }; let Ok(m) = x.metadata() else { continue }; v.push((!m.is_dir(), name, m.len(), ms(&m), m.file_type().is_symlink())); if v.len() == 5000 { break } } v.sort(); Ok((json!({"files": v.into_iter().map(|(f, name, size, at, link)| json!({"name": name, "dir": !f, "size": if f { size } else { 0 }, "at": at, "link": link})).collect::<Vec<_>>()}), vec![])) }
        "read" => { let f = free(root, path)?; let m = fs::metadata(&f).map_err(e)?; if !m.is_file() { return Err("this is no file".into()) } if m.len() > MOST as u64 { return Err(format!("{} MB is too large for the panel", m.len() >> 20)) } Ok((json!({"at": ms(&m)}), fs::read(&f).map_err(e)?)) }
        // written beside it first, so nobody ever sees half of it
        "write" => { let f = free(root, path)?; if f.is_dir() { return Err("there is a folder with this name".into()) } if body.len() > MOST { return Err("too large for the panel".into()) } let t = f.with_file_name(format!(".zurvan-{}.new", std::process::id())); let r = fs::write(&t, body).and_then(|_| fs::rename(&t, &f)); if r.is_err() { let _ = fs::remove_file(&t); } r.map_err(e)?; done() }
        "folder" => { fs::create_dir(free(root, path)?).map_err(e)?; done() }
        "move" => { let (a, b) = (free(root, path)?, free(root, s("to"))?); if b.symlink_metadata().is_ok() { return Err("there is something with this name already".into()) } fs::rename(a, b).map_err(e)?; done() }
        // first into the bin; what lies in the bin goes for good
        "trash" => { let f = free(root, path)?; let bin = root.join(".trash"); if f == bin { fs::remove_dir_all(&bin).map_err(e)?; return done() } if f.starts_with(&bin) { let m = f.symlink_metadata().map_err(e)?; if m.is_dir() { fs::remove_dir_all(&f) } else { fs::remove_file(&f) }.map_err(e)?; return done() } let m = f.symlink_metadata().map_err(e)?; let _ = m; fs::create_dir_all(&bin).map_err(e)?; let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()); fs::rename(&f, bin.join(format!("{now}-{}", f.file_name().unwrap().to_string_lossy()))).map_err(e)?; done() }
        "tables" => { let c = look(root)?; let mut st = c.prepare("SELECT name FROM sqlite_schema WHERE type = 'table' AND name NOT LIKE 'sqlite_%' ORDER BY name").map_err(|e| e.to_string())?; let names: Vec<String> = st.query_map([], |r| r.get(0)).map_err(|e| e.to_string())?.flatten().collect(); Ok((json!({"tables": names.iter().map(|n| json!({"name": n, "rows": c.query_row(&format!("SELECT COUNT(*) FROM {}", quoted(n)), [], |r| r.get::<_, i64>(0)).unwrap_or(-1)})).collect::<Vec<_>>()}), vec![])) }
        "query" => { let c = look(root)?; let skip = q["skip"].as_u64().unwrap_or(0).min(1 << 40) as usize; let table = s("table"); let text = if table.is_empty() { s("sql").to_string() } else { format!("SELECT * FROM {} LIMIT 101 OFFSET {skip}", quoted(table)) }; let skip = if table.is_empty() { skip } else { 0 }; let mut st = c.prepare(&text).map_err(|e| e.to_string())?; if !st.readonly() || st.column_count() == 0 { return Err("only questions (SELECT) are answered here".into()) }
            let columns: Vec<String> = st.column_names().into_iter().map(|x| x.to_string()).collect(); let n = columns.len(); let mut r = st.query([]).map_err(|e| e.to_string())?; let (mut rows, mut size, mut more, mut at) = (vec![], 0, false, 0); while let Some(x) = r.next().map_err(|e| e.to_string())? { at += 1; if at <= skip { continue } if rows.len() == 100 || size > 400_000 { more = true; break } let mut o = Vec::with_capacity(n); for i in 0..n { use rusqlite::types::ValueRef as V; let t = match x.get_ref(i).map_err(|e| e.to_string())? { V::Null => "NULL".into(), V::Integer(i) => i.to_string(), V::Real(f) => f.to_string(), V::Text(t) => { let t = String::from_utf8_lossy(t); if t.chars().count() > 300 { format!("{}…", t.chars().take(300).collect::<String>()) } else { t.into_owned() } }, V::Blob(b) => format!("[{} bytes]", b.len()) }; size += t.len(); o.push(t); } rows.push(o); } Ok((json!({"columns": columns, "rows": rows, "more": more}), vec![])) }
        _ => Err("there is no such work".into()),
    }
}
#[cfg(any(unix, test))] fn quoted(n: &str) -> String { format!("\"{}\"", n.replace('"', "\"\"")) }
#[cfg(any(unix, test))] fn look(root: &Path) -> Result<rusqlite::Connection, String> { let c = rusqlite::Connection::open_with_flags(root.join("site.db"), rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|_| "there is no database yet")?; let _ = c.busy_timeout(std::time::Duration::from_secs(10)); c.execute_batch("PRAGMA query_only = 1; PRAGMA trusted_schema = 0").map_err(|e| e.to_string())?; Ok(c) }
#[cfg(not(unix))] pub fn inside(_: &str, _: &str) -> Result<(), String> { Err("only on Linux".into()) }
#[cfg(any(unix, test))] fn copy(from: &Path, to: &Path) -> Result<(), String> { let c = rusqlite::Connection::open_with_flags(from, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e| e.to_string())?; let _ = c.busy_timeout(std::time::Duration::from_secs(30)); c.execute("VACUUM INTO ?1", [to.to_string_lossy()]).map_err(|e| e.to_string())?; sound(to) }
#[cfg(any(unix, test))] fn sound(p: &Path) -> Result<(), String> { let c = rusqlite::Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?; let r: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| format!("the database is damaged: {e}"))?; if r == "ok" { Ok(()) } else { Err(format!("the database is damaged: {r}")) } }
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn a_copy_is_whole() { let d = std::env::temp_dir().join(format!("zurvan-copy-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); let c = rusqlite::Connection::open(d.join("a.db")).unwrap(); c.pragma_update(None, "journal_mode", "WAL").unwrap(); c.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES(7)").unwrap(); copy(&d.join("a.db"), &d.join("b.db")).unwrap(); let n: i64 = rusqlite::Connection::open(d.join("b.db")).unwrap().query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap(); assert_eq!(n, 7); fs::write(d.join("c.db"), vec![7u8; 9000]).unwrap(); assert!(sound(&d.join("c.db")).is_err()); drop(c); let _ = fs::remove_dir_all(&d); }
    #[test] fn files_stay_in_their_folder() {
        let d = std::env::temp_dir().join(format!("zurvan-jail-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); let a = |q: J, b: &[u8]| answer(&d, &q, b); let c = rusqlite::Connection::open(d.join("site.db")).unwrap(); c.execute_batch("CREATE TABLE \"a \"\"b\"(x, y); INSERT INTO \"a \"\"b\" VALUES(1, 'z'), (NULL, x'00ff')").unwrap(); drop(c);
        a(json!({"do": "folder", "path": "/pic"}), b"").unwrap(); a(json!({"do": "write", "path": "pic/a.txt"}), b"hello").unwrap(); assert_eq!(a(json!({"do": "read", "path": "/pic/./a.txt"}), b"").unwrap().1, b"hello");
        for bad in ["../x", "/pic/../../x", "C:\\x", "a\0b", "a\nb", "/", "", "site.db", "/SITE.db-wal", ".zurvan-1.db", "./site.db"] { for w in ["read", "write", "folder", "trash"] { assert!(a(json!({"do": w, "path": bad}), b"x").is_err(), "{w} {bad}") } assert!(a(json!({"do": "move", "path": "/pic/a.txt", "to": bad}), b"").is_err(), "{bad}"); }
        assert!(a(json!({"do": "move", "path": "/pic", "to": "/pic"}), b"").is_err()); a(json!({"do": "move", "path": "/pic/a.txt", "to": "/b.txt"}), b"").unwrap(); let l = a(json!({"do": "files", "path": "/"}), b"").unwrap().0; assert_eq!((l["files"][0]["name"].as_str(), l["files"][1]["name"].as_str(), l["files"][1]["size"].as_u64()), (Some("pic"), Some("b.txt"), Some(5)));
        a(json!({"do": "trash", "path": "b.txt"}), b"").unwrap(); let l = a(json!({"do": "files", "path": ".trash"}), b"").unwrap().0; let n = l["files"][0]["name"].as_str().unwrap().to_string(); assert!(n.ends_with("-b.txt")); a(json!({"do": "trash", "path": format!(".trash/{n}")}), b"").unwrap(); assert!(a(json!({"do": "files", "path": ".trash"}), b"").unwrap().0["files"].as_array().unwrap().is_empty());
        assert_eq!(a(json!({"do": "tables"}), b"").unwrap().0["tables"], json!([{"name": "a \"b", "rows": 2}])); let r = a(json!({"do": "query", "table": "a \"b"}), b"").unwrap().0; assert_eq!((&r["columns"], &r["rows"]), (&json!(["x", "y"]), &json!([["1", "z"], ["NULL", "[2 bytes]"]]))); assert_eq!(a(json!({"do": "query", "sql": "SELECT 7 AS n"}), b"").unwrap().0["rows"], json!([["7"]]));
        for bad in ["DELETE FROM \"a \"\"b\"", "SELECT 1; DROP TABLE x", "PRAGMA journal_mode = DELETE", "VACUUM INTO 'x.db'", "CREATE TABLE z(a)", ""] { assert!(a(json!({"do": "query", "sql": bad}), b"").is_err(), "{bad}") } let _ = fs::remove_dir_all(&d);
    }
}
