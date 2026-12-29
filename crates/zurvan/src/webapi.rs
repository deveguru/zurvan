//! Everything that browsers offer, with types: `Web.RTCPeerConnection`, `Web.AudioContext`, `Web.document()`. The list is made from the official
//! definitions by `tools/scripts/webapi.mjs`. A program gets only what it names: nobody pays for the other fifteen thousand functions.
use crate::pack::Pack; use std::{collections::{HashMap, HashSet}, fmt::Write, io::Read, sync::LazyLock};
struct Thing { up: Option<&'static str>, fns: Vec<(&'static str, &'static str)> }
static ALL: LazyLock<(HashMap<&'static str, Thing>, &'static str)> = LazyLock::new(|| {
    let mut s = String::new(); flate2::read::GzDecoder::new(&include_bytes!("../web/webapi.txt.gz")[..]).read_to_string(&mut s).expect("the list of the web"); let s: &'static str = Box::leak(s.into_boxed_str()); let mut l = s.lines(); let version = l.next().unwrap_or(""); let mut m: HashMap<&str, Thing> = HashMap::new(); let mut now = "";
    for x in l { if let Some(h) = x.strip_prefix('#') { let mut p = h.split(' '); now = p.next().unwrap_or(""); m.insert(now, Thing { up: p.next().filter(|u| *u != "-"), fns: vec![] }); } else if let (Some(t), Some((n, f))) = (m.get_mut(now), x.split_once('\t')) { t.fns.push((n, f)) } } (m, version)
});
pub fn version() -> &'static str { ALL.1 }
/// How many things and functions there are.
pub fn size() -> (usize, usize) { (ALL.0.len(), ALL.0.values().map(|t| t.fns.len()).sum()) }
/// The functions of a thing and of what it is made from; its own come first.
fn of(n: &str) -> Vec<(&'static str, &'static str)> { let (mut o, mut seen, mut at): (Vec<(&str, &str)>, HashSet<&str>, Option<&str>) = (vec![], HashSet::new(), ALL.0.get_key_value(n).map(|x| *x.0)); while let Some(t) = at.and_then(|a| ALL.0.get(a)) { for f in &t.fns { if (o.is_empty() || f.0 != "new" || at == Some(n)) && seen.insert(f.0) { o.push(*f) } } at = t.up } o }
fn words(s: &str) -> impl Iterator<Item = &str> { s.split(|c: char| !c.is_ascii_alphanumeric() && c != '_').filter(|w| !w.is_empty()) }
/// The part of the web that a program uses, as a package called `Web`.
pub fn pack(used: &HashSet<String>) -> Option<Pack> {
    if !used.contains("Web") { return None } let mut want: Vec<&'static str> = ALL.0.keys().filter(|k| used.contains(**k)).copied().collect(); want.sort(); const DOORS: [(&str, &str, &str); 4] = [("window", "Window", ""), ("document", "Document", ".document"), ("navigator", "Navigator", ".navigator"), ("location", "Location", ".location")];
    let mut o = String::from("pub fn js(value: Js) -> Js { value }\nfn cut(values: List<Js>) -> List<Js> { var l = values; while (l.last() ?? Js.of(0)).is_none() { let _ = l.pop() }; l }\n"); for (n, t, at) in DOORS { if used.contains(n) { let _ = writeln!(o, "pub fn {n}() -> {t} {{ {t} {{ js: Js.window(){at} }} }}"); if !want.contains(&t) { want.push(t) } } }
    let mut seen: HashSet<&str> = want.iter().copied().collect(); let mut i = 0;
    while i < want.len() { let n = want[i]; i += 1; let _ = writeln!(o, "pub struct {n} {{ js: Js }}\npub fn {n}.of(value: Js) -> {n} {{ {n} {{ js: value }} }}"); for (f, line) in of(n) { if f != "of" && used.contains(f) { let line = line.replace('$', n); for w in words(&line) { if let Some((k, _)) = ALL.0.get_key_value(w) { let kind = line.contains(&format!(": {w}")) || line.contains(&format!("> {w}")) || line.contains(&format!("<{w}>")) || line.contains(&format!("{w} {{ js")); if kind && seen.insert(k) { want.push(k) } } } o += &line; o.push('\n') } } }
    Some(Pack { alias: "Web".into(), sees: vec![], files: vec![("web.zur".into(), o)], allow: vec![], through: false, name: "web".into() })
}
/// For a name that is not there: what the thing really has.
pub fn help(message: &str) -> Option<String> {
    let r = message.strip_prefix("`Web.")?; let (n, r) = r.split_once("` has no ")?; let f = r.split('`').nth(1)?; let all = of(n); if all.is_empty() { return None } let low = |s: &str| s.to_lowercase().replace('_', "");
    let far = |a: &str, b: &str| { let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect()); let mut d: Vec<usize> = (0..=b.len()).collect(); for i in 1..=a.len() { let mut p = d[0]; d[0] = i; for j in 1..=b.len() { let t = d[j]; d[j] = (d[j] + 1).min(d[j - 1] + 1).min(p + (a[i - 1] != b[j - 1]) as usize); p = t } } d[b.len()] };
    let best = all.iter().map(|x| (far(&low(f), &low(x.0)), x)).min_by_key(|x| x.0)?; let sig = |l: &str| l.split(" {").next().unwrap_or("").replace("pub fn $.", ""); Some(if best.0 <= 1 + f.len() / 3 { format!("did you mean `{}`?", sig(best.1.1)) } else { format!("everything of it: https://developer.mozilla.org/docs/Web/API/{n}") })
}
#[test] fn every_function_of_the_web_is_right() {
    // all of it at once: the whole list has to pass the checks of the language
    let mut used: HashSet<String> = HashSet::from(["Web".to_string()]); for (k, t) in &ALL.0 { used.insert(k.to_string()); used.extend(t.fns.iter().map(|f| f.0.to_string())); } let p = pack(&used).unwrap(); let r = crate::front::compile_with(vec![("a.zur".into(), "fn main() { print(1) }".into())], &[p]);
    if let Err((f, d)) = r { panic!("{} mistakes\n{}", d.len(), d.iter().take(25).map(|x| f.show(x)).collect::<Vec<_>>().join("\n")) } let (a, b) = size(); assert!(a > 1500 && b > 12_000, "{a} {b}");
}
