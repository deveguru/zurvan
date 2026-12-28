// The Zurvan compiler in the page: text in, a program for the same page out. No server takes part.
const text = new TextDecoder(), bytes = new TextEncoder();
export async function compiler(wasm) {
  let c; const made = await WebAssembly.compile(wasm), js = {}; for (const i of WebAssembly.Module.imports(made)) (js[i.module] ??= {})[i.name] = () => { throw new Error(`the compiler asked for ${i.name}`) };
  const fresh = async () => { c = (await WebAssembly.instantiate(made, js)).exports }; await fresh();
  const out = i => new Uint8Array(c.memory.buffer, c.p_out(i), c.p_len(i)).slice();
  return async (source, tests = false) => {
    const b = bytes.encode(source), p = c.p_alloc(b.length); new Uint8Array(c.memory.buffer).set(b, p);
    try { const ok = c.p_compile(p, b.length, +tests); const r = ok ? { ok: true, app: out(0), head: out(1) } : { ok: false, text: text.decode(out(1)) }; return r } catch (e) { const why = text.decode(out(1)) || e.message; await fresh(); return { ok: false, text: `the compiler stopped: ${why}` } }
  };
}
