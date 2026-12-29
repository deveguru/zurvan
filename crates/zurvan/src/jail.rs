//! What root must do with the files of a site is done here by a child that has given root away first. A site can put a link to any
//! place into its folder; whoever follows it as root reads or overwrites files of the whole server. This child sees the folder of
//! the site as the whole disk (chroot) and has the rights of that site only, so a link leads nowhere.
use std::{path::Path, process::{Command, Stdio}}; #[cfg(any(unix, test))] use std::fs; #[cfg(unix)] use std::path::PathBuf;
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
        _ => Err("there is no such work".into()),
    }; clean(); r
}
#[cfg(not(unix))] pub fn inside(_: &str, _: &str) -> Result<(), String> { Err("only on Linux".into()) }
#[cfg(any(unix, test))] fn copy(from: &Path, to: &Path) -> Result<(), String> { let c = rusqlite::Connection::open_with_flags(from, rusqlite::OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(|e| e.to_string())?; let _ = c.busy_timeout(std::time::Duration::from_secs(30)); c.execute("VACUUM INTO ?1", [to.to_string_lossy()]).map_err(|e| e.to_string())?; sound(to) }
#[cfg(any(unix, test))] fn sound(p: &Path) -> Result<(), String> { let c = rusqlite::Connection::open_with_flags(p, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?; let r: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0)).map_err(|e| format!("the database is damaged: {e}"))?; if r == "ok" { Ok(()) } else { Err(format!("the database is damaged: {r}")) } }
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn a_copy_is_whole() { let d = std::env::temp_dir().join(format!("zurvan-copy-{}", std::process::id())); let _ = fs::remove_dir_all(&d); fs::create_dir_all(&d).unwrap(); let c = rusqlite::Connection::open(d.join("a.db")).unwrap(); c.pragma_update(None, "journal_mode", "WAL").unwrap(); c.execute_batch("CREATE TABLE t(x); INSERT INTO t VALUES(7)").unwrap(); copy(&d.join("a.db"), &d.join("b.db")).unwrap(); let n: i64 = rusqlite::Connection::open(d.join("b.db")).unwrap().query_row("SELECT x FROM t", [], |r| r.get(0)).unwrap(); assert_eq!(n, 7); fs::write(d.join("c.db"), vec![7u8; 9000]).unwrap(); assert!(sound(&d.join("c.db")).is_err()); drop(c); let _ = fs::remove_dir_all(&d); }
}
