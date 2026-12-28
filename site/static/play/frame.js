// A program with a screen, in a frame of its own.
import { compiler } from "./compiler.js"; import { start } from "./zurvan.js"; import { get } from "./get.js";
const up = m => parent.postMessage(m, location.origin), app = document.getElementById("app"); let from = "";
app.addEventListener("zurvan-stop", e => up({ wrong: e.detail }));
addEventListener("message", async e => {
  if (e.source !== parent || e.origin !== location.origin || from) return; from = e.data.source;
  try { const [compile, runtime] = await Promise.all([get("compiler").then(compiler), get("runtime")]), t = performance.now(), p = await compile(from); if (!p.ok) return up({ wrong: p.text }); up({ compile: Math.max(1, Math.round(performance.now() - t)) }); await start(app, [p.app, runtime, p.head]) } catch (x) { up({ wrong: String(x.message ?? x) }) }
});
up("ready");
