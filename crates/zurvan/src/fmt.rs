//! `zurvan fmt`: indentation, trailing spaces and blank lines. It never moves code to another line, so it cannot change a program.
use crate::{diag::*, lex::*};
pub fn format(src: &str) -> Res<String> {
    let src = src.replace("\r\n", "\n"); let toks = lex(&src, 0)?; let mut out = String::new(); let (mut at, mut i, mut blank) = (0usize, 0usize, true);
    let mut open: Vec<usize> = vec![]; // indentation of the line that opened each bracket
    let mut text_end = 0usize; // end of a text that runs over several lines
    for line in src.split('\n') {
        let (s, e) = (at, at + line.len()); at = e + 1; let inside = s < text_end; let first = i; while i < toks.len() && toks[i].t != T::Eof && (toks[i].sp.s as usize) < at { i += 1 }
        let ts = &toks[first..i]; if line.trim().is_empty() && !inside { if !blank { out.push('\n') } blank = true; continue }
        let closes = |t: &Tok| matches!(t.t, T::P(")" | "]" | "}")); let lead = ts.iter().take_while(|t| closes(t)).count();
        let more = ts.first().is_some_and(|t| matches!(t.t, T::P("." | "??" | "&&" | "||" | "+" | "*" | "/" | "==" | "!=" | "<=" | ">="))) as usize;
        let ind = if inside { 0 } else if lead > 0 { open[open.len().saturating_sub(lead)..].first().copied().unwrap_or(0) } else { open.last().map_or(0, |x| x + 1) + more };
        for t in ts { match &t.t { T::P("(" | "[" | "{") => open.push(ind), T::P(")" | "]" | "}") => { open.pop(); } T::Str(_) => text_end = text_end.max(t.sp.e as usize), _ => {} } }
        // a line that ends inside a text keeps its spaces
        let open_text = text_end > e; if inside { out.push_str(if open_text { line } else { line.trim_end() }) } else { out.push_str(&"    ".repeat(ind)); out.push_str(if open_text { line.trim_start() } else { line.trim() }) }
        out.push('\n'); blank = false;
    }
    let mut o = out.trim_end().to_string(); o.push('\n'); Ok(o)
}
