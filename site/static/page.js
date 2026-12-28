import { line } from "./line.js"; import { night } from "./night.js"; import { song } from "./song.js";
const $ = s => document.querySelector(s), canvas = $(".stage canvas"), story = $(".story"), parts = [...story.querySelectorAll("section")], still = matchMedia("(prefers-reduced-motion: reduce)").matches;
const small = () => innerWidth <= 860, rtl = document.documentElement.dir === "rtl", soft = t => t * t * (3 - 2 * t), hold = (a, x, b) => Math.max(a, Math.min(b, x));
const names = parts.map(p => p.dataset.face), faces = [...new Set(names)];
const sky = night(still);
const l = await line(canvas, faces.map(f => `/static/${f}.webp${new URL(import.meta.url).search}`)).catch(e => (console.warn(e), null));
if (!l) document.documentElement.classList.add("plain"); else {
  const s = l.s; let due = false, want = 0, play = null, from = 0, busy = false; const needle = $(".needle"); let touch = [9, 9], t0 = 0;
  const ask = () => { if (!due) { due = true; requestAnimationFrame(frame) } };
  // where the round picture stands in each part: opposite to the words, larger than the window
  const seat = i => { const w = innerWidth, h = innerHeight; if (small()) return [w * .5, h * .33, Math.min(w * .62, h * .4)]; const left = (i % 2 === 1) !== rtl, r = Math.min(h * .56, w * .292); return [left ? Math.min(w * .27, r * .98) : w - Math.min(w * .268, r * .96), h * .515, r] };
  const frame = now => {
    due = false; if (!t0) t0 = now;
    // how far between two parts: 0 while one fills the window, then the pen starts
    const mid = scrollY + innerHeight * .5; let i = 0; parts.forEach((p, k) => { if (p.offsetTop + story.offsetTop <= mid) i = k });
    const here = parts[i], next = parts[i + 1]; let f = 0; if (next) { const a = here.offsetTop + here.offsetHeight - innerHeight * .45, b = next.offsetTop + innerHeight * .1; f = hold(0, (scrollY + innerHeight * .5 - story.offsetTop - a) / (b - a), 1) }
    s.from = faces.indexOf(names[i]); s.to = faces.indexOf(names[next ? i + 1 : i]); s.pen = s.from === s.to ? 0 : f; const a = seat(i), b = seat(next ? i + 1 : i), m = soft(f); s.x = a[0] + (b[0] - a[0]) * m; s.y = a[1] + (b[1] - a[1]) * m; s.reach = a[2] + (b[2] - a[2]) * m;
    s.grown = still ? 1 : hold(0, (now - t0) / 2600, 1); if (s.grown < 1) { s.grown = soft(s.grown); ask() } else s.grown = 1;
    needle.style.transform = `translate(${s.x}px, ${s.y}px)`;
    if (play) { const p = play.at(); if (Math.abs(scrollY - from) > innerHeight * .4) quiet(); else if (p >= 1) { const q = play; play = null; q.end(); document.documentElement.classList.remove("sings"); document.documentElement.classList.add("named"); setTimeout(() => document.documentElement.classList.remove("named"), 6200); sky.spell("زُروان", '"Markazi Text"'); setTimeout(() => { if (!play) sky.listen(null) }, 6000) } else { s.grown = Math.max(.0004, p); ask() } }
    s.push += (want - s.push) * .14; s.touch[0] += (touch[0] - s.touch[0]) * .2; s.touch[1] += (touch[1] - s.touch[1]) * .2; if (Math.abs(want - s.push) > .004 || want && Math.hypot(touch[0] - s.touch[0], touch[1] - s.touch[1]) > .002) ask();
    canvas.setAttribute("aria-label", (f < .5 ? here : next ?? here).dataset.about); l.draw(); document.documentElement.dataset.drawn = s.grown === 1 ? names[i] : "";
  };
  const quiet = () => { play?.stop(); play = null; sky.listen(null); document.documentElement.classList.remove("sings"); ask() };
  needle.addEventListener("click", async () => {
    if (play) return quiet(); if (busy) return; busy = true; from = scrollY;
    try { play = await song(`/static/${faces[s.pen > .5 ? s.to : s.from]}.webp${new URL(import.meta.url).search}`, l); sky.listen(play.ear); document.documentElement.classList.add("sings") } catch (e) { console.warn(e) } busy = false; ask()
  });
  addEventListener("keydown", e => { if (e.key === "Escape" && play) quiet() });
  if (!still) { addEventListener("pointermove", e => { if (e.pointerType === "touch") return; const x = (e.clientX - s.x) / s.reach, y = (e.clientY - s.y) / s.reach, r = canvas.getBoundingClientRect(); if (Math.hypot(x, y) < 1.15 && r.bottom > e.clientY) { if (!want) s.touch = [x, y]; touch = [x, y]; want = 1 } else want = 0; ask() }); document.addEventListener("pointerleave", () => { want = 0; ask() }) }
  addEventListener("scroll", ask, { passive: true }); addEventListener("resize", ask); ask();
}
$(".play button")?.addEventListener("click", e => { const f = document.createElement("iframe"); f.src = "/static/pong/index.html"; f.title = e.target.textContent; e.target.replaceWith(f); f.focus() });
