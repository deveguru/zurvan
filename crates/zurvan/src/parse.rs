//! Tokens to syntax tree. A new line ends a statement unless the line cannot be complete.
use crate::{ast::*, diag::*, lex::*, pack::Mark};

pub struct Ps { t: Vec<Tok>, i: usize, no_struct: bool }
type P<X> = Res<X>;

pub fn parse(src: &str, f: u32) -> P<Vec<Item>> { Ok(marked(src, f)?.0) }
/// Also says what is written before each declaration: `pub`, `closed`.
pub fn marked(src: &str, f: u32) -> P<(Vec<Item>, Vec<Mark>)> {
    let mut p = Ps { t: lex(src, f)?, i: 0, no_struct: false };
    let mut out = vec![]; let mut marks = vec![];
    let lines: Vec<&str> = src.lines().collect(); let (mut ln, mut seen) = (0, 0);
    while p.cur() != &T::Eof {
        let sp = p.sp();
        // doc comment: the `///` lines right above the item
        ln += src[seen..sp.s as usize].matches('\n').count(); seen = sp.s as usize;
        let mut doc: Vec<&str> = lines[..ln].iter().rev().map_while(|l| l.trim().strip_prefix("///")).map(str::trim).collect();
        doc.reverse();
        let mut m = Mark::default(); if p.eat_kw("pub") { m.open = true } if p.kw("closed") { let s = p.sp(); p.adv(); m.closed = true; if !p.kw("struct") { return errh("syntax", s, "only a `struct` can be closed", "`pub closed struct Money { }`: others may hold it, but not make or open it") } }
        marks.push(m); out.push(p.item(doc.join("\n"))?);
        while p.eat(";") {}
    }
    Ok((out, marks))
}

impl Ps {
    fn cur(&self) -> &T { &self.t[self.i].t }
    fn at(&self, k: usize) -> &T { &self.t[(self.i + k).min(self.t.len() - 1)].t }
    fn sp(&self) -> Span { self.t[self.i].sp }
    fn prev(&self) -> Span { self.t[self.i.max(1) - 1].sp }
    fn nl(&self) -> bool { self.t[self.i].nl }
    fn adv(&mut self) { if self.i < self.t.len() - 1 { self.i += 1 } }
    fn is(&self, p: &str) -> bool { matches!(self.cur(), T::P(q) if *q == p) }
    fn kw(&self, k: &str) -> bool { matches!(self.cur(), T::Id(q) if q == k) }
    fn eat(&mut self, p: &str) -> bool { let r = self.is(p); if r { self.adv() } r }
    fn eat_kw(&mut self, p: &str) -> bool { let r = self.kw(p); if r { self.adv() } r }
    fn show(&self) -> String { match self.cur() { T::Eof => "the end of the file".into(), T::Id(s) => format!("`{s}`"), T::P(s) => format!("`{s}`"), T::Int(n) => format!("`{n}`"), T::Float(n) => format!("`{n}`"), T::Str(_) => "a text".into() } }
    fn need(&mut self, p: &str) -> P<()> { if self.eat(p) { Ok(()) } else { err("syntax", self.sp(), format!("expected `{p}`, found {}", self.show())) } }
    fn id(&mut self, what: &str) -> P<String> {
        match self.cur() {
            T::Id(s) if KW.contains(&s.as_str()) => errh("syntax", self.sp(), format!("`{s}` is a word of the language and cannot be {what}"), "choose another name"),
            T::Id(s) => { let s = s.clone(); self.adv(); Ok(s) }
            _ => err("syntax", self.sp(), format!("expected {what}, found {}", self.show())),
        }
    }
    fn list<X>(&mut self, end: &str, mut f: impl FnMut(&mut Self) -> P<X>) -> P<Vec<X>> {
        let (mut v, ns) = (vec![], std::mem::replace(&mut self.no_struct, false));
        while !self.is(end) { v.push(f(self)?); if !self.eat(",") { break } }
        self.no_struct = ns;
        self.need(end)?;
        Ok(v)
    }

    // ---- items
    fn item(&mut self, doc: String) -> P<Item> {
        let sp = self.sp();
        let T::Id(k) = self.cur().clone() else { return errh("syntax", sp, format!("expected a declaration, found {}", self.show()), "a file holds `fn`, `struct`, `enum`, `const`, `service`, `agent`, `route` and `test`") };
        match k.as_str() {
            "fn" | "extern" => Ok(Item::Fn(self.func(doc)?)),
            "tool" => { self.adv(); let mut f = self.func(doc)?; f.tool = true; Ok(Item::Fn(f)) }
            "struct" => {
                self.adv(); let sp = self.sp(); let name = self.upper("a struct name")?; let tps = self.tparams()?.into_iter().map(|x| x.0).collect();
                self.need("{")?;
                let mut fields = vec![];
                while !self.is("}") { let n = self.id("a field name")?; self.need(":")?; fields.push((n, self.ty()?)); if !self.eat(",") && !self.nl() && !self.is("}") { return err("syntax", self.sp(), "expected `,` or a new line between fields") } }
                self.adv(); Ok(Item::Struct { name, sp, tps, fields })
            }
            "enum" => {
                self.adv(); let sp = self.sp(); let name = self.upper("an enum name")?; let tps = self.tparams()?.into_iter().map(|x| x.0).collect();
                self.need("{")?;
                let mut vars = vec![];
                while !self.is("}") { let n = self.upper("a variant name")?; let a = if self.eat("(") { self.list(")", |p| p.ty())? } else { vec![] }; vars.push((n, a)); if !self.eat(",") && !self.nl() && !self.is("}") { return err("syntax", self.sp(), "expected `,` or a new line between variants") } }
                self.adv(); Ok(Item::Enum { name, sp, tps, vars })
            }
            "const" => { self.adv(); let sp = self.sp(); let name = self.id("a constant name")?; let ty = if self.eat(":") { Some(self.ty()?) } else { None }; self.need("=")?; Ok(Item::Const { name, sp, ty, val: self.expr()? }) }
            "test" => {
                self.adv(); let nsp = self.sp(); let name = self.plain("a test name in quotes")?;
                let ps = if self.eat("(") { self.list(")", |p| p.param())? } else { vec![] };
                let needs = self.needs()?;
                Ok(Item::Test(name.clone(), FnD { recv: None, name, sp: nsp, tps: vec![], ps, ret: None, fails: Some(None), needs, body: Some(self.block()?), doc, tool: false }))
            }
            "service" => {
                self.adv(); let sp = self.sp(); let name = self.upper("a service name")?; self.need("{")?;
                let mut ops = vec![]; while !self.is("}") { ops.push(self.func(String::new())?); self.eat(","); } self.adv();
                Ok(Item::Service { name, sp, ops })
            }
            "route" => {
                self.adv(); let sp = self.sp(); let method = self.id("GET, POST, PUT, PATCH or DELETE")?;
                if !["GET", "POST", "PUT", "PATCH", "DELETE"].contains(&method.as_str()) { return err("syntax", sp, format!("unknown method `{method}`, use GET, POST, PUT, PATCH or DELETE")) }
                let sp = self.sp(); let path = self.plain("a path such as \"/users/{id}\"")?;
                Ok(Item::Route { method: method.clone(), path: path.clone(), f: self.sig(sp, None, format!("{method} {path}"), vec![], doc)? })
            }
            "agent" => {
                self.adv(); let sp = self.sp(); let name = self.upper("an agent name")?; self.need("{")?;
                let mut fields = vec![]; while !self.is("}") { let n = self.id("an agent setting")?; self.need(":")?; fields.push((n, self.expr()?)); self.eat(","); } self.adv();
                Ok(Item::Agent { name, sp, fields })
            }
            "class" | "interface" | "trait" | "impl" => errh("syntax", sp, format!("`{k}` does not exist"), "use `struct` for data and `fn Type.name(self) { }` for its methods"),
            "def" | "func" | "function" => errh("syntax", sp, format!("`{k}` is written `fn`"), "`fn add(a: i64, b: i64) -> i64 { a + b }`"),
            "import" | "use" | "from" | "include" => errh("syntax", sp, "there are no imports", "all .zur files of a project see each other; a package from `zurvan add` is used as `Shop.price(...)`"),
            _ => errh("syntax", sp, format!("expected a declaration, found `{k}`"), "statements live inside a function, for example `fn main() { }`"),
        }
    }
    fn plain(&mut self, what: &str) -> P<String> {
        match self.cur().clone() {
            T::Str(p) => { let mut s = String::new(); for x in &p { match x { Part::Lit(l) => s.push_str(l), Part::Ex(t) => { s.push('{'); for k in t { match &k.t { T::Id(i) => s.push_str(i), T::P(x) => s.push_str(x), _ => {} } } s.push('}') } } } self.adv(); Ok(s) }
            _ => err("syntax", self.sp(), format!("expected {what}, found {}", self.show())),
        }
    }
    fn upper(&mut self, what: &str) -> P<String> {
        let sp = self.sp(); let n = self.id(what)?;
        if !n.starts_with(|c: char| c.is_ascii_uppercase()) { return errh("naming", sp, format!("{what} starts with a capital letter"), format!("`{}{}`", n[..1].to_uppercase(), &n[1..])) }
        Ok(n)
    }
    /// `Order`, or `Shop.Order` out of a package.
    fn dotted(&mut self, what: &str) -> P<String> { let n = self.id(what)?; if n.starts_with(|c: char| c.is_ascii_uppercase()) && self.is(".") && matches!(self.at(1), T::Id(s) if s.starts_with(|c: char| c.is_ascii_uppercase())) { self.adv(); let m = self.id(what)?; return Ok(format!("{n}.{m}")) } Ok(n) }
    fn tparams(&mut self) -> P<Vec<(String, Option<String>)>> { if self.eat("<") { self.list(">", |p| { let n = p.upper("a type parameter")?; let b = if p.eat(":") { Some(p.upper("a bound")?) } else { None }; Ok((n, b)) }) } else { Ok(vec![]) } }
    fn needs(&mut self) -> P<Vec<(String, Span)>> { if self.eat_kw("needs") { self.need("{")?; self.list("}", |p| { let s = p.sp(); Ok((p.dotted("a service name")?, s)) }) } else { Ok(vec![]) } }
    fn param(&mut self) -> P<Param> {
        let mt = self.eat_kw("mut"); let sp = self.sp();
        if self.eat_kw("self") { return Ok(Param { name: "self".into(), mt, ty: TyE { k: TyK::Unit, sp }, range: None, sp }) }
        let name = self.id("a parameter name")?;
        if !self.eat(":") { return errh("syntax", self.sp(), format!("parameter `{name}` needs a type"), format!("`{name}: i64`")) }
        let ty = self.ty()?;
        let range = if self.eat_kw("in") { let a = self.int()?; let inc = self.eat("..="); if !inc { self.need("..")? } let b = self.int()?; Some((a, if inc { b } else { b - 1 })) } else { None };
        Ok(Param { name, mt, ty, range, sp })
    }
    fn int(&mut self) -> P<i128> { let n = self.eat("-"); match *self.cur() { T::Int(v) => { self.adv(); Ok(if n { -(v as i128) } else { v as i128 }) } _ => err("syntax", self.sp(), "expected a whole number") } }
    fn func(&mut self, doc: String) -> P<FnD> {
        let ext = self.eat_kw("extern");
        if !self.eat_kw("fn") { return err("syntax", self.sp(), format!("expected `fn`, found {}", self.show())) }
        let mut sp = self.sp(); let mut name = self.id("a function name")?; let mut recv = None;
        if self.eat(".") { recv = Some(name); sp = self.sp(); name = self.id("a method name")? }
        let tps = self.tparams()?;
        let mut f = self.sig(sp, recv, name, tps, doc)?;
        if ext { f.body = None }
        Ok(f)
    }
    fn sig(&mut self, sp: Span, recv: Option<String>, name: String, tps: Vec<(String, Option<String>)>, doc: String) -> P<FnD> {
        self.need("(")?;
        let ps = self.list(")", |p| p.param())?;
        let ret = if self.eat("->") { Some(self.ty()?) } else { None };
        let (mut fails, mut needs) = (None, vec![]);
        loop {
            if self.kw("needs") { needs = self.needs()? }
            else if self.eat_kw("fails") { fails = Some(if matches!(self.cur(), T::Id(s) if s.starts_with(|c: char| c.is_ascii_uppercase())) && !self.nl() { Some(self.ty()?) } else { None }) }
            else { break }
        }
        let body = if self.is("{") { Some(self.block()?) } else { None };
        Ok(FnD { recv, name, sp, tps, ps, ret, fails, needs, body, doc, tool: false })
    }
    fn ty(&mut self) -> P<TyE> {
        let sp = self.sp();
        let mut t = if self.eat_kw("fn") { self.need("(")?; let a = self.list(")", |p| p.ty())?; let r = if self.eat("->") { self.ty()? } else { TyE { k: TyK::Unit, sp } }; TyE { k: TyK::Fn(a, Box::new(r)), sp } }
        else if self.eat("(") { if self.eat(")") { TyE { k: TyK::Unit, sp } } else { let t = self.ty()?; self.need(")")?; t } }
        else if self.is("[") { return errh("syntax", sp, "a list type is written `List<T>`", "`List<i64>`") }
        else { let n = self.dotted("a type")?; let a = if self.eat("<") { self.list(">", |p| p.ty())? } else { vec![] }; TyE { k: TyK::Name(n, a), sp: sp.to(self.prev()) } };
        while self.is("?") && !self.nl() { self.adv(); t = TyE { sp: sp.to(self.prev()), k: TyK::Opt(Box::new(t)) } }
        Ok(t)
    }

    // ---- statements
    fn block(&mut self) -> P<Block> {
        let ns = std::mem::replace(&mut self.no_struct, false);
        self.need("{")?;
        let (mut st, mut last) = (vec![], None);
        loop {
            while self.eat(";") {}
            if self.is("}") { break }
            if self.cur() == &T::Eof { return err("syntax", self.sp(), "this block is never closed, `}` is missing") }
            let s = self.stmt()?;
            let block_like = matches!(&s.k, SK::Expr(e) if matches!(e.k, EK::If(..) | EK::Match(..) | EK::Block(_) | EK::Provide(..))) || matches!(s.k, SK::While(..) | SK::WhileLet(..) | SK::For(..));
            if self.is("}") { if let SK::Expr(e) = s.k { last = Some(Box::new(e)); break } st.push(s); break }
            if !self.is(";") && !self.nl() && !block_like { return errh("syntax", self.sp(), format!("unexpected {} after this statement", self.show()), "put each statement on its own line") }
            st.push(s);
        }
        let end = self.sp(); self.need("}")?; self.no_struct = ns;
        Ok(Block { st, last, end })
    }
    fn cond(&mut self) -> P<Expr> { let ns = std::mem::replace(&mut self.no_struct, true); let e = self.expr(); self.no_struct = ns; e }
    fn stmt(&mut self) -> P<Stmt> {
        let sp = self.sp();
        let k = if self.kw("let") || self.kw("var") {
            let mt = self.kw("var"); self.adv();
            if self.kw("mut") { return errh("syntax", self.sp(), "a name that can change is written with `var`", "`var x = 1`") }
            let name = if self.eat_kw("_") { "_".into() } else { self.id("a name")? }; let ty = if self.eat(":") { Some(self.ty()?) } else { None };
            if !self.eat("=") { return errh("syntax", self.sp(), format!("`{name}` needs a value"), format!("`let {name} = ...`")) }
            SK::Let { name, mt, ty, val: self.expr()? }
        } else if self.eat_kw("while") {
            if self.eat_kw("let") { let p = self.pat()?; self.need("=")?; let e = self.cond()?; SK::WhileLet(p, e, self.block()?) } else { let c = self.cond()?; SK::While(c, self.block()?) }
        } else if self.eat_kw("for") {
            let n = if self.eat_kw("_") { "_".into() } else { self.id("a name")? };
            if !self.eat_kw("in") { return errh("syntax", self.sp(), "expected `in`", "`for x in list { }` or `for i in 0..10 { }`") }
            let a = self.cond()?;
            let to = if self.is("..") || self.is("..=") { let inc = self.is("..="); self.adv(); Some((self.cond()?, inc)) } else { None };
            SK::For(n, a, to, self.block()?)
        } else if self.kw("assert") {
            self.adv();
            if self.is("!") && matches!(self.at(1), T::P("(")) { return errh("syntax", self.sp(), "`assert!(...)` is not Zurvan", "write `assert x == y`; to check that something is false write `assert !(x)` on purpose as `assert x == false`") }
            SK::Assert(self.expr()?)
        } else {
            let e = self.expr()?;
            let op = match self.cur() { T::P("=") => Some(None), T::P("+=") => Some(Some(Op::Add)), T::P("-=") => Some(Some(Op::Sub)), T::P("*=") => Some(Some(Op::Mul)), T::P("/=") => Some(Some(Op::Div)), T::P("%=") => Some(Some(Op::Rem)), _ => None };
            match op { Some(op) => { self.adv(); SK::Set { place: e, op, val: self.expr()? } } None => SK::Expr(e) }
        };
        Ok(Stmt { k, sp: sp.to(self.prev()) })
    }

    // ---- expressions
    pub fn expr(&mut self) -> P<Expr> {
        let sp = self.sp();
        let mut e = self.bin(0)?;
        loop {
            if self.kw("catch") { self.adv(); let n = if self.is("{") || self.eat_kw("_") { "_".into() } else { self.id("a name for the error")? }; let b = self.block_expr()?; e = Expr { sp: sp.to(self.prev()), k: EK::Catch(Box::new(e), n, Box::new(b)) } }
            else { return Ok(e) }
        }
    }
    fn block_expr(&mut self) -> P<Expr> { let sp = self.sp(); let b = self.block()?; Ok(Expr { k: EK::Block(b), sp: sp.to(self.prev()) }) }
    fn bin(&mut self, min: u8) -> P<Expr> {
        let sp = self.sp();
        let mut l = self.unary()?;
        loop {
            // tighter than `==`: `x ?? 0 == 1` means `(x ?? 0) == 1`
            if self.is("??") { if min >= 4 { return Ok(l) } self.adv(); let r = self.bin(3)?; l = Expr { sp: sp.to(self.prev()), k: EK::Or(Box::new(l), Box::new(r)) }; continue }
            let (op, pr) = match self.cur() {
                T::P("||") => (Op::Or, 1), T::P("&&") => (Op::And, 2), T::P("==") => (Op::Eq, 3), T::P("!=") => (Op::Ne, 3), T::P("<") => (Op::Lt, 3), T::P("<=") => (Op::Le, 3), T::P(">") => (Op::Gt, 3), T::P(">=") => (Op::Ge, 3),
                T::P("+") => (Op::Add, 5), T::P("-") if !self.nl() => (Op::Sub, 5), T::P("*") => (Op::Mul, 6), T::P("/") => (Op::Div, 6), T::P("%") => (Op::Rem, 6),
                T::Id(k) if !self.nl() && matches!(k.as_str(), "and" | "or" | "not" | "as" | "is") => return errh("syntax", self.sp(), format!("`{k}` is not an operator"), match k.as_str() { "and" => "and is `&&`", "or" => "or is `||`", "not" => "not is `!`", "as" => "convert with the type name: `u8(x)`", _ => "use `==`, or `match`" }),
                _ => return Ok(l),
            };
            if pr <= min { return Ok(l) }
            if pr == 3 && min == 3 { return Ok(l) }
            self.adv();
            let r = self.bin(pr)?;
            if pr == 3 && matches!(self.cur(), T::P("==" | "!=" | "<" | "<=" | ">" | ">=")) { return errh("syntax", self.sp(), "comparisons cannot be chained", "write `a < b && b < c`") }
            l = Expr { sp: sp.to(self.prev()), k: EK::Bin(op, Box::new(l), Box::new(r)) };
        }
    }
    fn unary(&mut self) -> P<Expr> {
        let sp = self.sp();
        if self.eat("-") { let e = self.unary()?; return Ok(Expr { sp: sp.to(self.prev()), k: EK::Neg(Box::new(e)) }) }
        if self.eat("!") { let e = self.unary()?; return Ok(Expr { sp: sp.to(self.prev()), k: EK::Not(Box::new(e)) }) }
        self.postfix()
    }
    fn args(&mut self) -> P<Vec<Arg>> {
        self.list(")", |p| {
            let mt = p.eat_kw("mut");
            let name = if let (T::Id(n), T::P(":")) = (p.cur().clone(), p.at(1)) { p.adv(); p.adv(); Some(n) } else { None };
            Ok(Arg { name, mt, e: p.expr()? })
        })
    }
    fn postfix(&mut self) -> P<Expr> {
        let sp = self.sp();
        let mut e = self.atom()?;
        loop {
            let k = if self.is("(") && !self.nl() { self.adv(); EK::Call(Box::new(e), self.args()?) }
            else if self.is("[") && !self.nl() { self.adv(); let ns = std::mem::replace(&mut self.no_struct, false); let i = self.expr()?; self.no_struct = ns; self.need("]")?; EK::Index(Box::new(e), Box::new(i)) }
            else if self.is("?") && !self.nl() { self.adv(); EK::Try(Box::new(e)) }
            else if self.is(".") {
                self.adv(); let n = match self.cur().clone() { T::Id(n) => { self.adv(); n } _ => return err("syntax", self.sp(), format!("expected a name after `.`, found {}", self.show())) };
                if self.is("(") && !self.nl() { self.adv(); EK::Method(Box::new(e), n, self.args()?) }
                else if let (EK::Name(p), true) = (&e.k, self.is("{") && !self.no_struct && !self.nl() && n.starts_with(|c: char| c.is_ascii_uppercase())) { if p.starts_with(|c: char| c.is_ascii_uppercase()) { let full = format!("{p}.{n}"); self.fields(full)? } else { EK::Field(Box::new(e), n) } }
                else { EK::Field(Box::new(e), n) }
            } else { return Ok(e) };
            e = Expr { sp: sp.to(self.prev()), k };
        }
    }
    fn atom(&mut self) -> P<Expr> {
        let sp = self.sp();
        let bx = |e| Box::new(e);
        let k = match self.cur().clone() {
            T::Int(v) => { self.adv(); EK::Int(v) }
            T::Float(v) => { self.adv(); EK::Float(v) }
            T::Str(p) => {
                self.adv(); let mut v = vec![];
                for x in p { v.push(match x { Part::Lit(s) => SPart::Lit(s), Part::Ex(t) => { let mut q = Ps { t, i: 0, no_struct: false }; let e = q.expr()?; if q.cur() != &T::Eof { return errh("syntax", q.sp(), format!("unexpected {} inside `{{ }}` in a text", q.show()), "for a real brace write `\\{`, or use a raw text r\"...\"") } SPart::Ex(e) } }) }
                EK::Str(v)
            }
            T::P("(") => { self.adv(); if self.eat(")") { EK::Unit } else { let ns = std::mem::replace(&mut self.no_struct, false); let e = self.expr()?; self.no_struct = ns; self.need(")")?; return Ok(Expr { sp: sp.to(self.prev()), k: e.k }) } }
            T::P("[") => {
                self.adv();
                if self.eat(":") { self.need("]")?; EK::Map(vec![]) } else if self.eat("]") { EK::List(vec![]) } else {
                    let ns = std::mem::replace(&mut self.no_struct, false);
                    let a = self.expr()?;
                    let r = if self.eat(":") { let b = self.expr()?; let mut v = vec![(a, b)]; if self.eat(",") { v.extend(self.list("]", |p| { let k = p.expr()?; p.need(":")?; Ok((k, p.expr()?)) })?) } else { self.need("]")? } EK::Map(v) }
                    else { let mut v = vec![a]; if self.eat(",") { v.extend(self.list("]", |p| p.expr())?) } else { self.need("]")? } EK::List(v) };
                    self.no_struct = ns; r
                }
            }
            T::P("{") => return self.block_expr(),
            T::P("|") | T::P("||") => {
                let ps = if self.eat("||") { vec![] } else { self.adv(); let mut v = vec![]; while !self.is("|") { let n = if self.eat_kw("_") { "_".into() } else { self.id("a parameter name")? }; let t = if self.eat(":") { Some(self.ty()?) } else { None }; v.push((n, t)); if !self.eat(",") { break } } self.need("|")?; v };
                EK::Lambda(ps, bx(self.expr()?))
            }
            T::P(".") => { self.adv(); EK::Dot(self.upper("a variant name")?) }
            T::Id(w) => match w.as_str() {
                "true" | "false" => { self.adv(); EK::Bool(w == "true") }
                "if" => return self.if_expr(),
                "match" => {
                    self.adv(); let s = self.cond()?; self.need("{")?; let mut arms = vec![];
                    while !self.is("}") {
                        let mut pats = vec![self.pat()?]; while self.eat("|") { pats.push(self.pat()?) }
                        let guard = if self.eat_kw("if") { Some(self.expr()?) } else { None };
                        self.need("=>")?;
                        let ns = std::mem::replace(&mut self.no_struct, false); let st = self.stmt()?; self.no_struct = ns;
                        let body = match st.k { SK::Expr(e) => e, _ => Expr { sp: st.sp, k: EK::Block(Block { end: st.sp, st: vec![st], last: None }) } };
                        let block = matches!(body.k, EK::Block(_)); arms.push(Arm { pats, guard, body });
                        if !self.eat(",") && !block && !self.nl() && !self.is("}") { return err("syntax", self.sp(), format!("expected `,` or a new line between cases, found {}", self.show())) }
                    }
                    self.adv(); EK::Match(bx(s), arms)
                }
                "fail" => { self.adv(); EK::Fail(bx(self.expr()?)) }
                "return" => { self.adv(); let none = self.nl() || self.is("}") || self.is(";") || self.is(",") || self.is(")"); EK::Return(if none { None } else { Some(bx(self.expr()?)) }) }
                "break" => { self.adv(); EK::Break }
                "continue" => { self.adv(); EK::Continue }
                "provide" => {
                    self.adv(); let n = self.dotted("a service name")?; self.need("{")?;
                    let mut v = vec![]; while !self.is("}") { let k = self.id("an operation name")?; self.need(":")?; v.push((k, self.expr()?)); self.eat(","); } self.adv();
                    EK::Provide(n, v, self.block()?)
                }
                "null" | "nil" | "None_" | "undefined" => return errh("syntax", sp, format!("`{w}` does not exist"), "a value that may be missing has the type `T?` and is `None` or `Some(x)`"),
                "self" => { self.adv(); EK::Name(w) }
                _ => {
                    let n = self.id("a value")?;
                    if self.is("{") && !self.no_struct && !self.nl() && n.starts_with(|c: char| c.is_ascii_uppercase()) {
                        self.fields(n)?
                    } else { EK::Name(n) }
                }
            },
            _ => return err("syntax", sp, format!("expected a value, found {}", self.show())),
        };
        Ok(Expr { k, sp: sp.to(self.prev()) })
    }
    /// The inside of `Point { x: 1, ..old }`.
    fn fields(&mut self, n: String) -> P<EK> {
        self.adv(); let (mut v, mut base) = (vec![], None);
        while !self.is("}") {
            if self.eat("..") { base = Some(Box::new(self.expr()?)); self.eat(","); break }
            let fsp = self.sp(); let f = self.id("a field name")?; let e = if self.eat(":") { self.expr()? } else { Expr { k: EK::Name(f.clone()), sp: fsp } }; v.push((f, e));
            if !self.eat(",") && !self.nl() && !self.is("}") { return err("syntax", self.sp(), "expected `,` between fields") }
        }
        self.need("}")?; Ok(EK::Struct(n, v, base))
    }
    fn if_expr(&mut self) -> P<Expr> {
        let sp = self.sp(); self.adv();
        let pat = if self.eat_kw("let") { let p = self.pat()?; self.need("=")?; Some(p) } else { None };
        let c = self.cond()?;
        let t = self.block_expr()?;
        let e = if self.eat_kw("else") { Some(if self.kw("if") { self.if_expr()? } else { self.block_expr()? }) } else if self.kw("elif") || self.kw("elseif") { return err("syntax", self.sp(), "write `else if`") } else { None };
        let sp = sp.to(self.prev());
        Ok(Expr { sp, k: match pat {
            None => EK::If(Box::new(c), Box::new(t), e.map(Box::new)),
            Some(p) => EK::Match(Box::new(c), vec![Arm { pats: vec![p], guard: None, body: t }, Arm { pats: vec![Pat { k: PK::Any, sp }], guard: None, body: e.unwrap_or(Expr { k: EK::Unit, sp }) }]),
        } })
    }
    fn pat(&mut self) -> P<Pat> {
        let sp = self.sp();
        let k = match self.cur().clone() {
            T::Int(_) | T::P("-" | ".." | "..=") => {
                let a = if self.is("..") || self.is("..=") { None } else { Some(self.int()?) };
                if a.is_some() && !self.is("..") && !self.is("..=") { PK::Int(a.unwrap()) } else {
                    let inc = self.is("..="); self.adv(); let b = if inc || matches!(self.cur(), T::Int(_)) || self.is("-") { let b = self.int()?; Some(if inc { b } else { b - 1 }) } else { None };
                    if a.is_none() && b.is_none() || a.zip(b).is_some_and(|(a, b)| a > b) { return errh("pattern", sp.to(self.prev()), "this range holds no number", "`1..=9`, `10..` or `..0`") } PK::Range(a, b)
                }
            }
            T::Str(_) => PK::Str(self.plain("a text")?),
            T::P(".") => { self.adv(); let n = self.upper("a variant name")?; self.pvar(None, n)? }
            T::Id(w) if w == "_" => { self.adv(); PK::Any }
            T::Id(w) if w == "true" || w == "false" => { self.adv(); PK::Bool(w == "true") }
            T::Id(w) => { let n = self.id("a pattern")?; if w.starts_with(|c: char| c.is_ascii_uppercase()) { if self.eat(".") { let v = self.upper("a variant name")?; if self.eat(".") { let w = self.upper("a variant name")?; self.pvar(Some(format!("{n}.{v}")), w)? } else { self.pvar(Some(n), v)? } } else { self.pvar(None, n)? } } else { PK::Bind(n) } }
            _ => return err("syntax", sp, format!("expected a pattern, found {}", self.show())),
        };
        Ok(Pat { k, sp: sp.to(self.prev()) })
    }
    fn pvar(&mut self, e: Option<String>, n: String) -> P<PK> { let a = if self.eat("(") { self.list(")", |p| p.pat())? } else { vec![] }; Ok(PK::Var(e, n, a)) }
}

pub const KW: &[&str] = &["fn", "let", "var", "mut", "if", "else", "match", "while", "for", "in", "return", "break", "continue", "struct", "enum", "const",
    "true", "false", "fail", "fails", "needs", "catch", "provide", "assert", "self", "_"];
