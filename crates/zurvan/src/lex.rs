//! Text to tokens. Strings with `{expr}` inside keep the tokens of each expression.
use crate::diag::*;

#[derive(Clone, Debug, PartialEq)]
pub enum T { Int(u64), Float(f64), Str(Vec<Part>), Id(String), P(&'static str), Eof }
#[derive(Clone, Debug, PartialEq)]
pub enum Part { Lit(String), Ex(Vec<Tok>) }
/// `nl`: the token is the first one on its line.
#[derive(Clone, Debug, PartialEq)]
pub struct Tok { pub t: T, pub sp: Span, pub nl: bool }

const PUNCT: &[&str] = &["..=", "->", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "+=", "-=", "*=", "/=", "%=", "..",
    "(", ")", "[", "]", "{", "}", ",", ":", ";", ".", "+", "-", "*", "/", "%", "<", ">", "=", "!", "?", "|", "@"];

pub fn lex(src: &str, f: u32) -> Res<Vec<Tok>> { Lx { b: src.as_bytes(), src, f, i: 0 }.run(false).map(|x| x.0) }

struct Lx<'a> { b: &'a [u8], src: &'a str, f: u32, i: usize }
impl Lx<'_> {
    fn sp(&self, s: usize) -> Span { Span { f: self.f, s: s as u32, e: self.i as u32 } }
    fn peek(&self, k: usize) -> u8 { self.b.get(self.i + k).copied().unwrap_or(0) }
    /// `inner`: stop at the `}` that closes an expression inside a string.
    fn run(&mut self, inner: bool) -> Res<(Vec<Tok>, usize)> {
        let (mut out, mut nl, mut depth) = (vec![], true, 0);
        loop {
            while self.i < self.b.len() {
                match self.b[self.i] {
                    b'\n' => { nl = true; self.i += 1 }
                    b' ' | b'\t' | b'\r' => self.i += 1,
                    b'/' if self.peek(1) == b'/' => while self.i < self.b.len() && self.b[self.i] != b'\n' { self.i += 1 },
                    b'/' if self.peek(1) == b'*' => { let s = self.i; self.i += 2; return errh("syntax", self.sp(s), "`/* */` comments do not exist", "start every comment line with `//`") }
                    _ => break,
                }
            }
            let s = self.i;
            if s >= self.b.len() {
                if inner { return err("syntax", self.sp(s), "this `{` inside the text is never closed") }
                out.push(Tok { t: T::Eof, sp: self.sp(s), nl: true });
                return Ok((out, s));
            }
            let c = self.b[s];
            let t = if c.is_ascii_digit() { self.num()? }
            else if c == b'"' { self.string()? }
            else if c == b'r' && (self.peek(1) == b'"' || self.peek(1) == b'#' && matches!(self.peek(2), b'"' | b'#')) { self.raw()? }
            else if c.is_ascii_alphabetic() || c == b'_' {
                while self.peek(0).is_ascii_alphanumeric() || self.peek(0) == b'_' { self.i += 1 }
                T::Id(self.src[s..self.i].into())
            } else {
                if inner && depth == 0 && c == b'}' { out.push(Tok { t: T::Eof, sp: Span { f: self.f, s: s as u32, e: s as u32 + 1 }, nl: true }); self.i += 1; return Ok((out, s)) }
                match PUNCT.iter().find(|p| self.src[s..].starts_with(**p)) {
                    Some(p) => { if *p == "{" { depth += 1 } else if *p == "}" { depth -= 1 } self.i += p.len(); T::P(p) }
                    None => {
                        let ch = self.src[s..].chars().next().unwrap(); self.i += ch.len_utf8();
                        let help = match ch { '\'' => "text uses double quotes: \"like this\"", '&' => "`&&` means and; there are no references in Zurvan, values are shared safely by themselves", _ => "names use the letters a-z, digits and `_`; any language is fine inside \"text\"" };
                        return errh("syntax", self.sp(s), format!("unexpected character `{ch}`"), help);
                    }
                }
            };
            out.push(Tok { t, sp: self.sp(s), nl });
            nl = false;
        }
    }
    fn num(&mut self) -> Res<T> {
        let s = self.i;
        let radix = match (self.peek(0), self.peek(1)) { (b'0', b'x') => 16, (b'0', b'b') => 2, _ => 10 };
        if radix != 10 { self.i += 2 }
        let ds = self.i;
        while self.peek(0).is_ascii_alphanumeric() && (radix == 16 || self.peek(0).is_ascii_digit()) || self.peek(0) == b'_' { self.i += 1 }
        let mut float = false;
        if radix == 10 {
            if self.peek(0) == b'.' && self.peek(1).is_ascii_digit() { float = true; self.i += 1; while self.peek(0).is_ascii_digit() || self.peek(0) == b'_' { self.i += 1 } }
            if matches!(self.peek(0), b'e' | b'E') && (self.peek(1).is_ascii_digit() || matches!(self.peek(1), b'-' | b'+') && self.peek(2).is_ascii_digit()) {
                float = true; self.i += 2; while self.peek(0).is_ascii_digit() { self.i += 1 }
            }
        }
        if self.peek(0).is_ascii_alphabetic() { self.i += 1; return errh("syntax", self.sp(s), "a number cannot be followed by a letter", "write the type on the name: `let x: u8 = 5`") }
        let txt = self.src[ds..self.i].replace('_', "");
        if float { return Ok(T::Float(txt.parse().unwrap())) }
        match u64::from_str_radix(&txt, radix) { Ok(v) => Ok(T::Int(v)), Err(_) => err("number_range", self.sp(s), "this number does not fit in 64 bits") }
    }
    fn raw(&mut self) -> Res<T> {
        let s = self.i; self.i += 1; let mut h = 0;
        while self.peek(0) == b'#' { h += 1; self.i += 1 }
        self.i += 1;
        let end = format!("\"{}", "#".repeat(h));
        match self.src.get(self.i..).and_then(|r| r.find(&end)) {
            Some(n) => { let t = self.src[self.i..self.i + n].to_string(); self.i += n + end.len(); Ok(T::Str(vec![Part::Lit(t)])) }
            None => err("syntax", self.sp(s), "this text is never closed"),
        }
    }
    fn string(&mut self) -> Res<T> {
        let s = self.i; self.i += 1;
        let (mut parts, mut cur) = (vec![], String::new());
        loop {
            let Some(ch) = self.src[self.i..].chars().next() else { self.i = s + 1; return err("syntax", self.sp(s), "this text is never closed") };
            let at = self.i; self.i += ch.len_utf8();
            match ch {
                '"' => break,
                '\\' => {
                    let e = self.peek(0); self.i += 1;
                    cur.push(match e {
                        b'n' => '\n', b't' => '\t', b'r' => '\r', b'0' => '\0', b'\\' => '\\', b'"' => '"', b'{' => '{', b'}' => '}',
                        b'u' if self.peek(0) == b'{' => {
                            let n = self.src[self.i..].find('}').unwrap_or(0);
                            let v = u32::from_str_radix(&self.src[self.i + 1..self.i + n.max(1)], 16).ok().and_then(char::from_u32);
                            self.i += n + 1;
                            match v { Some(c) => c, None => return err("syntax", self.sp(at), "bad `\\u{...}` character code") }
                        }
                        _ => return errh("syntax", Span { f: self.f, s: at as u32, e: at as u32 + 2 }, "unknown escape", "known escapes: \\n \\t \\r \\0 \\\\ \\\" \\{ \\} \\u{1F600}"),
                    });
                }
                '{' => {
                    if !cur.is_empty() { parts.push(Part::Lit(std::mem::take(&mut cur))) }
                    let (toks, _) = self.run(true)?;
                    if toks.len() == 1 { return errh("syntax", self.sp(at), "empty `{}` inside text", "write a value: `{name}`; for a real brace write `\\{`") }
                    parts.push(Part::Ex(toks));
                }
                c => cur.push(c),
            }
        }
        if !cur.is_empty() || parts.is_empty() { parts.push(Part::Lit(cur)) }
        Ok(T::Str(parts))
    }
}
