// Runs programs that only write text away from the page, so one that never ends can simply be stopped.
import { compiler } from "./compiler.js"; import { load } from "./zurvan.js";
import { get } from "./get.js";
const ready = Promise.all([get("compiler").then(compiler), get("runtime")]);
onmessage = async ({ data: { source, tests } }) => {
  const [compile, runtime] = await ready, say = (kind, text) => postMessage({ kind, text }); postMessage({ kind: "ready" });
  const t0 = performance.now(), p = await compile(source, tests), t1 = performance.now(); if (!p.ok) { say("wrong", p.text); return postMessage({ kind: "end", code: 1 }) }
  let left = 200_000; const ask = (what, s) => { if (what === 0) { if ((left -= s.length) > 0) say("out", s) } else if (what === 1) say("log", s); else if (what === 4) say("wrong", s); else if (what === 2 || what === 5) say("log", "[a picture]") };
  const run = await load({ runtime, app: p.app, head: p.head }, ask), t2 = performance.now(); let code = 0;
  if (tests) { const n = JSON.parse(new TextDecoder().decode(p.head)).prog.tests.length; let bad = 0; for (let i = 0; i < n; i++) { const r = run.test(i, 100, 1); if (!r) break; if (!r.ok) bad++; say(r.ok ? "good" : "wrong", `${r.ok ? "ok    " : "FAILED"}  ${r.name}${r.message ? "\n        " + r.message.trim().replace(/\n/g, "\n        ") : ""}`) } say(bad ? "wrong" : "good", `${n - bad} passed, ${bad} failed`); code = bad ? 1 : 0 } else code = run.main();
  postMessage({ kind: "end", code, compile: t1 - t0, run: performance.now() - t2, size: p.app.length });
};
