// Runs a page that was built with `--target web --tests` without a browser. usage: node node.mjs FOLDER [runs] [seed]
// prints the same JSON as `zurvan test --json`, or the lines of `main`
import { readFileSync } from "node:fs"; import { pathToFileURL } from "node:url"; import { resolve } from "node:path";
const [dir, runs = "0", seed = "0"] = process.argv.slice(2), f = n => readFileSync(`${dir}/${n}`); const glue = pathToFileURL(resolve(dir, "zurvan.js")), { load, libs } = await import(glue), libraries = await libs(f("app.json"), glue.href);
const out = []; const open = () => load({ app: f("app.wasm"), runtime: f("runtime.wasm"), head: f("app.json") }, (w, s) => { if (w === 0) out.push(s); else if (w === 4) { out.push(s + "\n"); process.exitCode = 1 } else out.push(`${w} ${s}\n`) }, libraries);
let p = await open();
if (runs === "0") { p.main(); process.stdout.write(out.join("")) } else {
  const tests = []; for (let i = 0; ; i++) { let t; try { t = p.test(i, Number(runs), Number(seed)) } catch (e) { t = { name: `test ${i}`, ok: false, message: e instanceof RangeError ? "too many nested calls" : `internal error: ${e.message}`, output: "" }; p = await open() } if (!t) break; tests.push(t) }
  console.log(JSON.stringify({ tests }));
}
