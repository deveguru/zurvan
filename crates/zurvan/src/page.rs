//! Outside of a browser there is no page; and building one: `zurvan build --target web`.
use crate::{ir::IProg, rt::*};
use std::path::Path;
fn no(c: &mut Ctx, _: &[u64]) -> u64 { c.fail("this works only in a web page: build it with `--target web`") }
pub const TABLE: &[(&str, F)] = &[("App.start_", no), ("Stage.play_", no), ("Browser.keep", no), ("Browser.load", no), ("Browser.forget", no), ("Browser.title", no), ("Browser.go", no), ("Browser.fetch", no), ("Browser.after", no), ("Browser.copy", no), ("Browser.tone", no), ("Browser.now", no), ("Js.ask_", no), ("Js.back_", no)];

/// The runtime without and with `Regex`.
const RUNTIME: [&[u8]; 2] = [include_bytes!("../web/runtime.wasm.gz"), include_bytes!("../web/runtime-patterns.wasm.gz")]; const GLUE: &str = include_str!("../web/zurvan.js");
/// Writes the files of a page into a folder and says how large they are, as they are and packed.
/// `libs`: the npm packages of the project and the paths of their files in the page, which `Js.library` gives.
pub fn write(mut p: IProg, dir: &Path, title: &str, tests: bool, libs: &[(String, String)]) -> Result<(usize, usize), String> {
    use std::io::{Read, Write}; if !tests { p.tests.clear() } let (code, mut head, names) = crate::front::pack(p)?;
    if !libs.is_empty() { let mut h: serde_json::Value = serde_json::from_str(&head).map_err(|e| e.to_string())?; h["libraries"] = libs.iter().map(|(n, f)| (n.clone(), serde_json::Value::String(f.clone()))).collect::<serde_json::Map<_, _>>().into(); head = h.to_string() } let mut rt = vec![]; flate2::read::GzDecoder::new(RUNTIME[names.iter().any(|n| n.starts_with("Regex.")) as usize]).read_to_end(&mut rt).map_err(|e| e.to_string())?;
    let e = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;"); let three = head.contains("zurvan-three");
    // three.js comes from `zurvan engine add three` when it is there; otherwise the page expects three.module.js beside it
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?; let mut module = "./three.module.js";
    #[cfg(not(target_arch = "wasm32"))] if three && !dir.join("three.module.js").exists() { if let Ok((m, _)) = crate::engine::locate("three") { let b = m.parent().unwrap_or(Path::new(".")); for (f, core) in [("three.module.min.js", "three.core.min.js"), ("three.module.js", "three.core.js")] { if b.join(f).is_file() && [f, core].iter().all(|x| std::fs::copy(b.join(x), dir.join(x)).is_ok()) { module = if f.contains("min") { "./three.module.min.js" } else { "./three.module.js" }; break } } } }
    let html = format!("<!doctype html>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{}</title>\n{}<div id=\"app\"></div>\n<script type=\"module\">import {{ start }} from \"./zurvan.js\"; start(document.getElementById(\"app\"))</script>\n", e(title), if three { format!("<script type=\"importmap\">{{\"imports\":{{\"three\":\"{module}\"}}}}</script>\n") } else { String::new() });
    std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?; let (mut all, mut small) = (0, 0);
    for (n, d) in [("app.wasm", &code[..]), ("app.json", head.as_bytes()), ("runtime.wasm", &rt), ("zurvan.js", GLUE.as_bytes()), ("index.html", html.as_bytes())] {
        // a page that somebody already made their own stays
        let at = dir.join(n); if n == "index.html" && at.exists() { continue } std::fs::write(&at, d).map_err(|e| format!("{}: {e}", at.display()))?; all += d.len(); let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::best()); let _ = z.write_all(d); small += z.finish().map_or(0, |v| v.len())
    }
    Ok((all, small))
}
