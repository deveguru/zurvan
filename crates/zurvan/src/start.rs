//! `zurvan new NAME --with blog,shop` and `zurvan with blog`: whole sites from pieces. A piece is one file of ordinary Zurvan
//! code that is copied into the project and belongs to it from then on.
use std::{fs, path::Path};
const BASE: &str = include_str!("pieces/main.zur");
/// Name, what it needs besides itself, what it is, its code.
pub const PIECES: &[(&str, &[&str], &str, &str)] = &[
    ("users", &[], "people who sign in, and a management page", include_str!("pieces/users.zur")),
    ("blog", &["users"], "articles in Markdown", include_str!("pieces/blog.zur")),
    ("shop", &["users"], "products, basket, orders, payment with any gateway", include_str!("pieces/shop.zur")),
    ("form", &["users"], "a contact form", include_str!("pieces/form.zur")),
    ("docs", &["users"], "texts that can be searched", include_str!("pieces/docs.zur")),
    ("server", &["users"], "the control panel of a server; `zurvan panel` installs it", include_str!("pieces/server.zur")),
    ("assistant", &["docs"], "an AI assistant that answers from these texts", include_str!("pieces/assistant.zur")),
];
pub fn list() -> String { PIECES.iter().map(|p| format!("  {:<10} {}{}", p.0, p.2, if p.1.is_empty() { String::new() } else { format!(" (brings {})", p.1.join(", ")) })).collect::<Vec<_>>().join("\n") }
fn with_needs(ask: &[String]) -> Result<Vec<&'static str>, String> {
    fn put(n: &str, o: &mut Vec<&'static str>) -> Result<(), String> { let p = PIECES.iter().find(|p| p.0 == n).ok_or_else(|| format!("there is no piece `{n}`; there are:\n{}", list()))?; if !o.contains(&p.0) { for x in p.1 { put(x, o)? } o.push(p.0) } Ok(()) }
    let mut o = vec![]; for a in ask { put(a, &mut o)? } o.sort_by_key(|n| PIECES.iter().position(|p| p.0 == *n)); Ok(o)
}
/// The file that ties the pieces together; only this one is written again.
fn tie(have: &[&str]) -> String {
    let all = |f: &str| if have.is_empty() { "[]".to_string() } else { format!("{}_{f}(){}", have[0], have[1..].iter().map(|n| format!(".concat({n}_{f}())")).collect::<String>()) };
    let mut o = format!("// Written by `zurvan with`: {}\nfn menu() -> List<Menu> {{ {} }}\nfn pieces_setup() fails needs {{ Db, Clock, Env }} {{\n{}}}\n", if have.is_empty() { "no pieces yet".into() } else { have.join(", ") }, all("menu"), have.iter().map(|n| format!("    {n}_setup()?\n")).collect::<String>());
    if have.contains(&"users") { o.push_str(&format!("fn admin_links() -> List<Menu> {{ {} }}\n", all("admin"))) } o
}
fn present(d: &Path) -> Vec<String> { PIECES.iter().filter(|p| d.join(format!("{}.zur", p.0)).exists()).map(|p| p.0.to_string()).collect() }
/// `url`: the address of the site with https, for search engines; empty when it is not known yet.
pub fn site(d: &Path, ask: &[String], lang: &str, url: &str) -> Result<String, String> {
    let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(); if !["en", "fa"].contains(&lang) { return Err("--lang is `en` or `fa`".into()) } if d.exists() { return Err(format!("{} already exists", d.display())) }
    if name.is_empty() || name.chars().any(|c| "\"\\{}\n".contains(c)) { return Err("this name does not work for a site".into()) } let url = url.trim_end_matches('/'); if !url.is_empty() && (!url.starts_with("https://") || url.chars().any(|c| "\"\\{} \n".contains(c))) { return Err("--url is the address of the site with https, such as https://shop.example".into()) } let have = with_needs(ask)?; let e = |e: std::io::Error| e.to_string();
    fs::create_dir_all(d).map_err(e)?; fs::write(d.join("main.zur"), BASE.replace("%NAME%", &name).replace("%LANG%", lang).replace("const ADDRESS: str = \"\"", &format!("const ADDRESS: str = \"{url}\""))).map_err(e)?; for n in &have { fs::write(d.join(format!("{n}.zur")), PIECES.iter().find(|p| p.0 == *n).unwrap().3).map_err(e)? } fs::write(d.join("pieces.zur"), tie(&have)).map_err(e)?;
    Ok(format!("{} is ready with {}.\n  zurvan run {name}        look at it on http://localhost:8080\n  zurvan test {name}       its tests{}", d.display(), if have.is_empty() { "one page".into() } else { have.join(", ") }, if have.contains(&"users") { "\nThe first start prints a link for making your account." } else { "" }))
}
/// The sources of the control panel.
pub fn panel(lang: &str) -> Vec<(String, String)> { let have = with_needs(&["server".into()]).unwrap(); let mut v = vec![("main.zur".to_string(), BASE.replace("%NAME%", "Zurvan").replace("%LANG%", if lang == "fa" { "fa" } else { "en" })), ("pieces.zur".into(), tie(&have))]; for n in have { v.push((format!("{n}.zur"), PIECES.iter().find(|p| p.0 == n).unwrap().3.into())) } v }
/// Adds pieces to a site; files that are there already are never written over.
pub fn with(d: &Path, ask: &[String]) -> Result<String, String> {
    if !fs::read_to_string(d.join("pieces.zur")).is_ok_and(|t| t.starts_with("// Written by `zurvan with`")) { return Err("this is no site made by `zurvan new NAME --with ...`: there is no pieces.zur".into()) } let had = present(d); let want: Vec<String> = had.iter().cloned().chain(ask.iter().cloned()).collect(); let have = with_needs(&want)?; let new: Vec<&&str> = have.iter().filter(|n| !had.iter().any(|h| h == *n)).collect();
    let e = |e: std::io::Error| e.to_string(); for n in &new { fs::write(d.join(format!("{n}.zur")), PIECES.iter().find(|p| p.0 == **n).unwrap().3).map_err(e)? } fs::write(d.join("pieces.zur"), tie(&have)).map_err(e)?; Ok(if new.is_empty() { "nothing new: everything is there already".into() } else { format!("added {}", new.iter().map(|n| **n).collect::<Vec<_>>().join(", ")) })
}
#[cfg(test)] mod tests {
    use super::*;
    /// Whatever somebody puts together has no mistakes.
    #[test] fn every_mix_compiles() { for bits in 0..1u32 << PIECES.len() { let ask: Vec<String> = PIECES.iter().enumerate().filter(|(i, _)| bits >> i & 1 == 1).map(|(_, p)| p.0.to_string()).collect(); let have = with_needs(&ask).unwrap(); if have.len() != ask.len() { continue } let lang = if bits % 2 == 0 { "fa" } else { "en" };
        let mut src = vec![("main.zur".to_string(), BASE.replace("%NAME%", "x").replace("%LANG%", lang)), ("pieces.zur".into(), tie(&have))]; for n in &have { src.push((format!("{n}.zur"), PIECES.iter().find(|p| p.0 == *n).unwrap().3.into())) } if let Err((f, e)) = crate::front::compile(src) { panic!("{ask:?}: {}", f.show(&e[0])) } } }
}
