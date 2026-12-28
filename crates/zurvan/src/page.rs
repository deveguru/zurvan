//! Outside of a browser there is no page; and building one: `zurvan build --target web`.
use crate::{ir::IProg, opt, rt::*, wasm};
use std::path::Path;
fn no(c: &mut Ctx, _: &[u64]) -> u64 { c.fail("this works only in a web page: build it with `--target web`") }
pub const TABLE: &[(&str, F)] = &[("App.start_", no), ("Stage.play_", no), ("Browser.keep", no), ("Browser.load", no), ("Browser.forget", no), ("Browser.title", no), ("Browser.go", no), ("Browser.fetch", no), ("Browser.after", no), ("Browser.copy", no), ("Browser.tone", no), ("Browser.now", no)];

/// The runtime without and with `Regex`.
const RUNTIME: [&[u8]; 2] = [include_bytes!("../web/runtime.wasm.gz"), include_bytes!("../web/runtime-patterns.wasm.gz")]; const GLUE: &str = include_str!("../web/zurvan.js");
/// Writes the files of a page into a folder and says how large they are, as they are and packed.
pub fn write(mut p: IProg, dir: &Path, title: &str, tests: bool) -> Result<(usize, usize), String> {
    use std::io::{Read, Write}; if !tests { p.tests.clear() } let room = |p: &IProg| p.fns.iter().flat_map(|f| f.blocks.iter().flatten()).map(|i| match i { crate::ir::I::Rt(_, _, a, _) | crate::ir::I::New(_, _, _, a) => a.len(), _ => 0 }).max().unwrap_or(0).max(16);
    opt::optimize(&mut p); let keep = opt::used(&p); let (code, used) = wasm::compile(&p, &keep)?; let buf = room(&p); for f in &mut p.fns { f.blocks.clear(); f.name.clear() }
    let names = wasm::names(&used); let head = serde_json::json!({ "names": names, "room": buf, "prog": p }).to_string(); let mut rt = vec![]; flate2::read::GzDecoder::new(RUNTIME[names.iter().any(|n| n.starts_with("Regex.")) as usize]).read_to_end(&mut rt).map_err(|e| e.to_string())?;
    let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;"); let three = head.contains("zurvan-three"); let html = format!("<!doctype html>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n{}<div id=\"app\"></div>\n<script type=\"module\">import {{ start }} from \"./zurvan.js\"; start(document.getElementById(\"app\"))</script>\n", e(title), if three { "<script type=\"importmap\">{\"imports\":{\"three\":\"./three.module.js\"}}</script>\n" } else { "" });
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?; let (mut all, mut small) = (0, 0);
    for (n, d) in [("app.wasm", &code[..]), ("app.json", head.as_bytes()), ("runtime.wasm", &rt), ("zurvan.js", GLUE.as_bytes()), ("index.html", html.as_bytes())] {
        // a page that somebody already made their own stays
        let at = dir.join(n); if n == "index.html" && at.exists() { continue } std::fs::write(&at, d).map_err(|e| format!("{}: {e}", at.display()))?; all += d.len(); let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::best()); let _ = z.write_all(d); small += z.finish().map_or(0, |v| v.len())
    }
    Ok((all, small))
}
