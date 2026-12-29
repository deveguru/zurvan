// Writes crates/zurvan/web/webapi.txt.gz: everything a browser offers, as Zurvan functions, made from the official definitions
// (WebIDL of W3C and WHATWG, collected by the package @webref/idl, MIT). The compiler takes out of it only what a program names.
// usage: node webapi.mjs FOLDER_OF_@webref/idl FILE_webidl2.js VERSION
import { readFileSync, readdirSync, writeFileSync } from "node:fs"; import { gzipSync } from "node:zlib"; import { createRequire } from "node:module"; import { dirname, join, resolve } from "node:path"; import { fileURLToPath } from "node:url";
const [dir, parser, version] = process.argv.slice(2), { parse } = createRequire(import.meta.url)(resolve(parser)), root = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const defs = new Map(), partial = [], includes = [];
for (const f of readdirSync(dir).filter(f => f.endsWith(".idl")).sort()) for (const d of parse(readFileSync(join(dir, f), "utf8"))) { d.from = f.slice(0, -4); if (d.type === "includes") includes.push(d); else if (d.partial) partial.push(d); else if (!defs.has(d.name)) defs.set(d.name, d) }
for (const p of partial) { const d = defs.get(p.name); if (d) d.members.push(...p.members); else { p.partial = false; defs.set(p.name, p) } }
for (const i of includes) { const d = defs.get(i.target), m = defs.get(i.includes); if (d && m) d.members.push(...m.members) }
const INT = new Set(["byte", "octet", "short", "unsigned short", "long", "unsigned long", "long long", "unsigned long long"]), FLOAT = new Set(["float", "unrestricted float", "double", "unrestricted double"]), TEXT = new Set(["DOMString", "USVString", "ByteString", "CSSOMString"]);
// words of the language cannot be names of functions
const WORDS = new Set("fn let var mut if else match while for in return break continue struct enum const true false fail fails needs catch provide assert self".split(" ")), named = n => WORDS.has(n) || !/^[A-Za-z][A-Za-z0-9_]*$/.test(n) || n.endsWith("_") ? `do_${n.replace(/[^A-Za-z0-9]/g, "_").replace(/_+$/, "")}` : n;
const isThing = n => { const d = defs.get(n); return d && (d.type === "interface" || d.type === "dictionary" || d.type === "namespace") };
/// [type of Zurvan, how a value comes out of a `Js` called `r`]
function type(t, out, sure) {
  if (!t) return ["", ""]; if (t.nullable && !sure) { const [k, how] = type(t, out, true); return k === "Js" ? [k, how] : [`${k}?`, how] }
  if (t.union) return ["Js", "r"]; if (t.generic === "sequence" || t.generic === "FrozenArray" || t.generic === "ObservableArray") { const [k] = type(t.idlType[0], out); return k.includes("?") || !k ? ["Js", "r"] : [`List<${k}>`, k] } if (t.generic) return ["Js", "r"];
  const n = t.idlType; if (TEXT.has(n)) return ["str", "r.as_text()"]; if (n === "boolean") return ["bool", "r.as_bool()"]; if (n === "bigint" || INT.has(n)) return ["i64", "r.as_int()"]; if (FLOAT.has(n)) return ["f64", "r.as_number()"]; if (n === "undefined") return ["", ""];
  const d = defs.get(n); if (!d) return ["Js", "r"]; if (d.type === "typedef") return type(d.idlType, out); if (d.type === "enum") return ["str", "r.as_text()"]; if (d.type === "interface") return [n, `${n} { js: r }`]; if (d.type === "dictionary") return out ? ["Js", "r"] : [n, ""]; return ["Js", "r"];
}
const handler = t => !t.union && !t.generic && /^(EventHandler|OnErrorEventHandler|OnBeforeUnloadEventHandler)$/.test(t.idlType), callback = t => { if (t.union || t.generic) return null; let d = defs.get(t.idlType); return d && (d.type === "callback" || d.type === "callback interface") ? d : null };
const give = (n, k) => k.endsWith("?") ? `match ${n} { Some(x) => ${give("x", k.slice(0, -1))}, None => Js.none() }` : k === "Js" ? n : isThing(k) ? `${n}.js` : k.startsWith("List<") && isThing(k.slice(5, -1)) ? `Js.of(${n}.map(|x| x.js))` : `Js.of(${n})`;
/// A value of the browser as the Zurvan type `k`; lists of lists and lists that may be missing too. `d` names the variables of nested lists.
const conv = (v, k, d = 0) => {
  if (k === "Js") return v; if (isThing(k)) return `${k} { js: ${v} }`;
  const plain = { str: "as_text", i64: "as_int", f64: "as_number", bool: "as_bool" }[k]; if (plain) return `${v}.${plain}()`;
  if (k.endsWith("?")) return `if ${v}.is_none() { None } else { Some(${conv(v, k.slice(0, -1), d)}) }`;
  if (k.startsWith("List<")) { const x = "xyzuvw"[d]; return `${v}.as_list().map(|${x}| ${conv(x, k.slice(5, -1), d + 1)})` }
  return v;
};
const back = (call, k, how) => {
  if (!k) return [``, `{ let _ = ${call} }`]; if (k === "Js") return [` -> Js`, `{ ${call} }`];
  if (k.startsWith("List<") || k.startsWith("List") && k.endsWith("?")) return [` -> ${k}`, `{ let r = ${call}; ${conv("r", k)} }`];
  if (k.endsWith("?")) return [` -> ${k}`, `{ let r = ${call}; if r.is_none() { None } else { Some(${how}) } }`];
  return [` -> ${k}`, `{ let r = ${call}; ${how} }`];
};
const same = (a, b) => a === b ? a : a.replace("?", "") === b.replace("?", "") ? `${a.replace("?", "")}?` : "Js";
/// Several forms of one function become one, with everything that differs as `Js` and everything that may be missing at the end.
function join1(forms) {
  const most = forms.reduce((a, b) => b.length > a.length ? b : a, []), least = Math.min(...forms.map(f => f.filter(a => !a.optional && !a.variadic).length)); const out = [];
  most.forEach((a, i) => {
    let k = forms.filter(f => f[i]).map(f => { const t = f[i].idlType; if (handler(t)) return "fn(Js)"; const cb = callback(t); if (cb && !t.nullable) { const n = cb.type === "callback" ? cb.arguments.length : 1; return n <= 4 && n > 0 ? `fn(${Array(n).fill("Js").join(", ")})` : "Js" } const [k] = type(t, false); return f[i].variadic ? (k.includes("?") ? "Js" : `List<${k || "Js"}>`) : k || "Js" }).reduce(same);
    const may = i >= least || a.optional; out.push({ n: named(a.name) === "self" ? "it" : named(a.name), k, may: may && !k.startsWith("fn(") && !a.variadic, more: a.variadic })
  });
  // what may be missing has a question mark; a needed one after it too, so that places stay right
  return out;
}
const sig = ps => ps.map(p => `${p.n}: ${p.may && !p.k.endsWith("?") ? `${p.k}?` : p.k}`).join(", ");
const vals = ps => { if (!ps.length) return "[]"; const one = p => p.k.startsWith("fn(") ? `Js.back${p.k.split("Js").length - 1}(${p.n})` : give(p.n, p.may && !p.k.endsWith("?") ? `${p.k}?` : p.k); const last = ps.at(-1); const fix = ps.filter(p => !p.more).map(one).join(", "); return last.more ? (last.k === "List<Js>" ? `[${fix}].concat(${last.n})` : `[${fix}].concat(${last.n}.map(|x| ${give("x", last.k.slice(5, -1))}))`) : `[${fix}]` };
const trim = (ps, v) => ps.some(p => p.may) ? `cut(${v})` : v;
let text = `@webref/idl ${version}\n`, count = 0, things = 0; const doc = d => `https://developer.mozilla.org/docs/Web/API/${d}`;
for (const d of [...defs.values()].sort((a, b) => a.name < b.name ? -1 : 1)) {
  if (!["interface", "namespace", "dictionary"].includes(d.type)) continue; const N = d.name === "console" ? "WebConsole" : d.name, lines = new Map(), put = (n, l) => { if (!lines.has(n)) { lines.set(n, l); count++ } }, global = `Js.window().${d.name}`;
  if (d.type === "dictionary") {
    put("new", `pub fn $.new() -> $ { $ { js: Js.object() } }`);
    for (const m of d.members) { const cb = handler(m.idlType) || callback(m.idlType), n = m.name; let [k] = type(m.idlType, false); k ||= "Js"; if (k.endsWith("?")) k = k.slice(0, -1); put(named(n), cb ? `pub fn $.${named(n)}(self, value: fn(Js)) -> $ { Js.assign(self.js, Js.of(${JSON.stringify(n)}), Js.back1(value)); self }` : `pub fn $.${named(n)}(self, value: ${k}) -> $ { Js.assign(self.js, Js.of(${JSON.stringify(n)}), ${give("value", k)}); self }`) }
  } else {
    const made = d.members.filter(m => m.type === "constructor"); if (made.length) { const ps = join1(made.map(m => m.arguments)); put("new", `pub fn $.new(${sig(ps)}) -> $ { $ { js: Js.build(${global}, ${trim(ps, vals(ps))}) } }`) }
    const ops = new Map(); for (const m of d.members) if (m.type === "operation" && m.name) { const k = (m.special === "static" ? "s " : "") + m.name; ops.set(k, [...ops.get(k) ?? [], m]) }
    for (const [key, ms] of ops) { const n = ms[0].name, st = d.type === "namespace" || ms[0].special === "static", ps = join1(ms.map(m => m.arguments)), kinds = ms.map(m => type(m.idlType, true)), [k, how] = kinds.every(x => x[0] === kinds[0][0]) ? kinds[0] : ["Js", "r"], at = st ? (/^(console|CSS|WebAssembly)$/.test(N) || d.type === "namespace" ? `Js.window().${d.name}` : global) : "self.js"; const [r, body] = back(`Js.method(${at}, ${JSON.stringify(n)}, ${trim(ps, vals(ps))})`, k, how); put(named(n), `pub fn $.${named(n)}(${[st ? "" : "self", sig(ps)].filter(Boolean).join(", ")})${r} ${body}`) }
    for (const m of d.members) if (m.type === "attribute") {
      const n = m.name, st = m.special === "static" || d.type === "namespace", at = st ? global : "self.js", me = st ? "" : "self", name = Js => `Js.of(${JSON.stringify(n)})`;
      if (handler(m.idlType)) { put(named(n), `pub fn $.${named(n)}(${me}, work: fn(Js)) { Js.assign(${at}, ${name()}, Js.back1(work)) }`); continue }
      const [k, how] = type(m.idlType, true); const [r, body] = back(`Js.field(${at}, ${name()})`, k || "Js", how || "r"); put(named(n), `pub fn $.${named(n)}(${me})${r} ${body}`);
      if (!m.readonly && !callback(m.idlType)) { let [w] = type(m.idlType, false); w ||= "Js"; put(`set_${named(n)}`, `pub fn $.set_${named(n)}(${[me, `value: ${w}`].filter(Boolean).join(", ")}) { Js.assign(${at}, ${name()}, ${give("value", w)}) }`) }
    }
    if (d.type === "interface") for (const m of d.members) if (m.type === "const") put(m.name, `pub fn $.${m.name}() -> i64 { ${global}.${m.name}.as_int() }`);
  }
  things++; text += `#${N} ${d.inheritance ?? "-"} ${d.from}\n` + [...lines].map(([n, l]) => `${n}\t${l}\n`).join("");
}
writeFileSync(join(root, "crates", "zurvan", "web", "webapi.txt.gz"), gzipSync(text, { level: 9 })); writeFileSync(join(root, "target", "webapi.txt"), text); console.log(things, "things,", count, "functions,", text.length, "letters,", gzipSync(text, { level: 9 }).length, "packed");
