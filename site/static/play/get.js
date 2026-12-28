// The compiler and the runtime are kept packed: 0.5 MB each.
export async function get(name) { const r = await fetch(new URL(`./${name}.bin`, import.meta.url)); if (!r.ok) throw new Error(`${name}: ${r.status}`); return new Uint8Array(await new Response(r.body.pipeThrough(new DecompressionStream("gzip"))).arrayBuffer()) }
