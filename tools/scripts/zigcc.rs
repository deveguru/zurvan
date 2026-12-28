// `zig cc` / `zig ar` for static Linux: drops the target flags cc-rs adds, because Zig spells targets differently.
use std::{env, process::{Command, exit}};
fn main() {
    let exe = env::current_exe().unwrap();
    let ar = exe.file_stem().unwrap().to_string_lossy().contains("ar");
    let zig = exe.parent().unwrap().parent().unwrap().join("zig").join("zig.exe");
    let mut c = Command::new(zig);
    if ar { c.arg("ar"); } else { c.args(["cc", "-target", "x86_64-linux-musl"]); }
    let mut it = env::args_os().skip(1);
    while let Some(a) = it.next() {
        let s = a.to_string_lossy();
        if !ar && s.starts_with("--target=") { continue; }
        if !ar && (s == "-target" || s == "--target") { it.next(); continue; }
        c.arg(a);
    }
    exit(c.status().map(|s| s.code().unwrap_or(1)).unwrap_or(1));
}
