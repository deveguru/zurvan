//! Source files, positions and error messages.
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Span { pub f: u32, pub s: u32, pub e: u32 }
impl Span { pub fn to(self, o: Span) -> Span { Span { f: self.f, s: self.s, e: o.e.max(self.e) } } }

#[derive(Clone, Debug)]
pub struct Diag { pub code: &'static str, pub msg: String, pub sp: Span, pub help: Option<String> }
pub type Res<T> = Result<T, Diag>;
pub fn err<T>(code: &'static str, sp: Span, msg: impl Into<String>) -> Res<T> { Err(Diag { code, msg: msg.into(), sp, help: None }) }
pub fn errh<T>(code: &'static str, sp: Span, msg: impl Into<String>, help: impl Into<String>) -> Res<T> {
    Err(Diag { code, msg: msg.into(), sp, help: Some(help.into()) })
}

/// Name and text of every file; the starts of the lines are worked out once.
#[derive(Default)]
pub struct Files(pub Vec<(String, String)>, std::cell::RefCell<std::collections::HashMap<u32, Vec<usize>>>);
impl Files {
    pub fn new(v: Vec<(String, String)>) -> Files { Files(v, Default::default()) }
    /// 1-based line and column (in characters), and the text of that line.
    pub fn pos(&self, sp: Span) -> (usize, usize, &str) {
        let src = &self.0[sp.f as usize].1;
        let at = (sp.s as usize).min(src.len());
        let mut c = self.1.borrow_mut(); let starts = c.entry(sp.f).or_insert_with(|| std::iter::once(0).chain(src.match_indices('\n').map(|x| x.0 + 1)).collect());
        let ln = starts.partition_point(|s| *s <= at) - 1; let ls = starts[ln];
        let le = src[at..].find('\n').map_or(src.len(), |i| at + i);
        (ln + 1, src[ls..at].chars().count() + 1, src[ls..le].trim_end())
    }
    pub fn at(&self, sp: Span) -> String { let (l, c, _) = self.pos(sp); format!("{}:{l}:{c}", self.0[sp.f as usize].0) }
    pub fn show(&self, d: &Diag) -> String {
        let (l, c, text) = self.pos(d.sp);
        let n = self.0[d.sp.f as usize].1.get(d.sp.s as usize..d.sp.e as usize).map_or(1, |t| t.lines().next().unwrap_or("").chars().count()).max(1);
        let pad = " ".repeat(l.to_string().len());
        let mut o = String::new();
        let _ = write!(o, "error[{}]: {}\n{pad}--> {}:{l}:{c}\n{pad} |\n{l} | {}\n{pad} | {}{}", d.code, d.msg, self.0[d.sp.f as usize].0,
            text.replace('\t', " "), " ".repeat(c - 1), "^".repeat(n));
        if let Some(h) = &d.help { let _ = write!(o, "\n{pad} = help: {h}"); }
        o
    }
    pub fn json(&self, d: &Diag) -> serde_json::Value {
        let (l, c, _) = self.pos(d.sp);
        serde_json::json!({"code": d.code, "message": d.msg, "help": d.help, "file": self.0[d.sp.f as usize].0, "line": l, "column": c})
    }
}
