//! `tool`, `agent` and `route` become ordinary Zurvan code before checking, so they follow exactly the same rules.
use crate::{ast::*, diag::*, parse};
use std::{collections::{BTreeSet, HashMap}, fmt::Write};

fn src(f: &Files, sp: Span) -> String { f.0[sp.f as usize].1[sp.s as usize..sp.e as usize].to_string() }
fn needs(n: &BTreeSet<String>) -> String { if n.is_empty() { String::new() } else { format!(" needs {{ {} }}", n.iter().cloned().collect::<Vec<_>>().join(", ")) } }
fn quote(s: &str) -> String { serde_json::to_string(s).unwrap().replace('{', "\\{").replace('}', "\\}") }

/// A route that takes `body` wants text; files come through `req: Request`.
const TEXT: &str = "if r_.headers.has(\"%bytes\") { return Response.error(415, \"the body must be UTF-8 text\") }\n";

pub fn expand(items: Vec<(Item, bool)>, files: &mut Files) -> Res<Vec<(Item, bool)>> {
    let (mut out, mut made, mut tools, mut routes, mut all) = (vec![], String::new(), HashMap::new(), String::new(), BTreeSet::new());
    for (i, _) in &items { if let Item::Fn(f) = i { if f.tool {
        let ns: BTreeSet<String> = f.needs.iter().map(|n| n.0.clone()).collect(); if f.recv.is_some() || !f.tps.is_empty() { return err("tool", f.sp, "a tool is a plain function without type parameters") }
        if f.doc.is_empty() { return errh("tool", f.sp, format!("tool `{}` needs a description, the model reads it", f.name), "write a line above it: `/// Finds ...`") }
        let fields: String = f.ps.iter().map(|p| format!("{}: {}, ", p.name, src(files, p.ty.sp))).collect(); let args: Vec<String> = f.ps.iter().map(|p| format!("a_.{}", p.name)).collect(); let call = format!("{}({}){}", f.name, args.join(", "), if f.fails.is_some() { "?" } else { "" }); let n = &f.name;
        let _ = writeln!(made, "struct Args_{n} {{ {fields} }}\nfn tool_{n}() -> Tool{} {{ Tool {{ name: {}, about: {}, schema: Json.schema(|_: Args_{n}| {{}}), call: |t_| {{ let a_: Args_{n} = Json.decode(t_)?; {} }} }} }}", needs(&ns), quote(n), quote(&f.doc), if f.ret.is_some() { format!("Json.encode({call})") } else { format!("{call}; \"done\"") });
        tools.insert(n.clone(), ns);
    } } }
    let mut count = 0;
    for (i, b) in items {
        match i {
            Item::Agent { name, sp, fields } => {
                let mut m: HashMap<String, Expr> = HashMap::new(); for (k, e) in fields { if !["model", "system", "tools", "budget", "steps"].contains(&k.as_str()) { return errh("agent", e.sp, format!("an agent has no setting `{k}`"), "model, system, tools, budget, steps") } m.insert(k, e); }
                for k in ["model", "budget"] { if !m.contains_key(k) { return errh("agent", sp, format!("agent `{name}` needs `{k}`"), if k == "budget" { "every agent has a limit: `budget: 5000` (tokens)" } else { "`model: \"gpt-5-mini\"`" }) } }
                let mut ns: BTreeSet<String> = ["Ai".to_string()].into(); let mut ts = vec![];
                if let Some(t) = m.get("tools") { let EK::List(v) = &t.k else { return err("agent", t.sp, "`tools` is a list of `tool` functions: `[search, order]`") }; for x in v { let EK::Name(n) = &x.k else { return err("agent", x.sp, "expected the name of a `tool`") }; let Some(k) = tools.get(n) else { return errh("agent", x.sp, format!("`{n}` is not a tool"), "declare it with `tool fn`") }; ns.extend(k.iter().cloned()); ts.push(format!("tool_{n}()")) } }
                let g = |k: &str, d: &str| m.get(k).map_or(d.to_string(), |e| src(files, e.sp)); let set = format!("{}, {}, {}, [{}], {}, {}", quote(&name), g("model", ""), g("system", "\"\""), ts.join(", "), g("budget", ""), g("steps", "8"));
                let _ = writeln!(made, "fn {name}.talk(history: List<AiMsg>) -> AgentResult fails{0} {{ agent_run_({set}, history, None)? }}\nfn {name}.run(input: str) -> str fails{0} {{ agent_run_({set}, [AiMsg.user(input)], None)?.text }}\nfn {name}.live(history: List<AiMsg>, words: Channel<str>) -> AgentResult fails{0} {{ agent_run_({set}, history, Some(words))? }}", needs(&ns));
            }
            Item::Route { method, path, mut f } => {
                count += 1; let ns: BTreeSet<String> = f.needs.iter().map(|n| n.0.clone()).collect(); let (mut take, mut args) = (String::new(), vec![]);
                for p in &f.ps {
                    let t = src(files, p.ty.sp); let n = &p.name; args.push(n.clone()); let inpath = path.contains(&format!("{{{n}}}")) || path.ends_with(&format!("{{{n}...}}"));
                    let bad = "return Response.error(400,"; let from = if inpath { format!("p_[\"{n}\"]") } else { format!("(r_.query.get(\"{n}\") ?? {{ {bad} \"`{n}` is missing\") }})") };
                    let _ = match (t.as_str(), n.as_str()) { ("Request", _) => writeln!(take, "let {n} = r_"), (_, "body") if t != "str" => writeln!(take, "{TEXT}let body: {t} = Json.decode(r_.body) catch e {{ {bad} e.message) }}"), ("str", "body") => writeln!(take, "{TEXT}let body = r_.body"), ("str", _) => writeln!(take, "let {n} = {from}"), ("str?", _) => writeln!(take, "let {n} = r_.query.get(\"{n}\")"),
                        ("i64", _) => writeln!(take, "let {n} = {from}.to_i64() ?? {{ {bad} \"`{n}` is not a whole number\") }}"), ("f64", _) => writeln!(take, "let {n} = {from}.to_f64() ?? {{ {bad} \"`{n}` is not a number\") }}"), _ => return errh("route", p.sp, format!("`{n}` cannot be read from a request as `{t}`"), "path and query values are `str`, `i64`, `f64` or `str?`; JSON goes into `body: YourStruct`; everything is in `req: Request`") };
                }
                for part in path.split('/') { if let Some(n) = part.strip_prefix('{').and_then(|x| x.strip_suffix('}')) { let n = n.strip_suffix("...").unwrap_or(n); if !f.ps.iter().any(|p| p.name == n) { return errh("route", f.sp, format!("the path has `{{{n}}}`, but the route does not take it"), format!("`({n}: str)`")) } } }
                let call = format!("route_{count}_({})", args.join(", ")); let ret = f.ret.as_ref().map(|t| src(files, t.sp));
                let call = match &f.fails { None => call, Some(Some(t)) if src(files, t.sp) == "HttpError" => format!("({call} catch e {{ return Response.error(e.status, e.message) }})"), Some(_) => format!("({call} catch e {{ log_(\"{method} {{r_.path}}: {{e}}\"); return Response.error(500, \"internal error\") }})") };
                let done = match ret.as_deref() { None => format!("{call}; Response.text(\"\")"), Some("Response") => call, Some("Html") => format!("Response.html({call})"), Some("str") => format!("Response.text({call})"), Some(_) => format!("Response.json({call})") };
                let _ = writeln!(made, "fn answer_{count}_(r_: Request, p_: Map<str, str>) -> Response{} {{\n{take}{done}\n}}", needs(&ns));
                // fixed paths win over paths with a variable
                let line = format!("if r_.method == \"{method}\" {{ if let Some(p_) = path_match_({}, r_.path) {{ return answer_{count}_(r_, p_) }} }}\n", quote(&path)); if path.contains('{') { routes.push_str(&line) } else { routes.insert_str(0, &line) }
                all.extend(ns); f.name = format!("route_{count}_"); out.push((Item::Fn(f), b));
            }
            i => out.push((i, b)),
        }
    }
    if count > 0 { let _ = writeln!(made, "fn app(r_: Request) -> Response{} {{\n{routes}Response.error(404, \"not found\")\n}}", needs(&all)); }
    if !made.is_empty() { let i = files.0.len() as u32; files.0.push(("<made from agent, tool and route>".into(), made.clone())); out.extend(parse::parse(&made, i)?.into_iter().map(|x| (x, false))) }
    Ok(out)
}
