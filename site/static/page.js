// What the pages do: tabs, copying, searching, faces that draw themselves, the needle, and running code.
import { line } from "./line.js"; import { night } from "./night.js";
const $ = (s, r = document) => r.querySelector(s), all = (s, r = document) => [...r.querySelectorAll(s)], root = document.documentElement, still = matchMedia("(prefers-reduced-motion: reduce)").matches, stamp = new URL(import.meta.url).search, fa = root.lang === "fa";
root.classList.add("js"); const sky = night(still);

for (const t of all(".tabbed")) {
  const b = all("[role=tab]", t), p = all(".pane", t), open = i => { b.forEach((x, k) => { x.setAttribute("aria-selected", k === i); x.tabIndex = k === i ? 0 : -1 }); p.forEach((x, k) => x.classList.toggle("on", k === i)) }; open(/Windows/.test(navigator.userAgent) && b[1]?.textContent === "Windows" ? 1 : 0);
  b.forEach((x, i) => { x.addEventListener("click", () => open(i)); x.addEventListener("keydown", e => { const d = { ArrowRight: 1, ArrowLeft: -1 }[e.key]; if (!d) return; const k = (i + (fa ? -d : d) + b.length) % b.length; open(k); b[k].focus() }) });
}
document.addEventListener("click", async e => { const b = e.target.closest("[data-copy]"); if (!b) return; const old = b.dataset.old ??= b.textContent; try { await navigator.clipboard.writeText(b.dataset.copy); b.textContent = fa ? "کپی شد" : "copied" } catch { b.textContent = fa ? "نشد" : "failed" } setTimeout(() => b.textContent = old, 1400) });

{ const box = $(".find input"); if (box) {
  const rows = all(".shelf tbody tr").map(r => [r, r.textContent.toLowerCase(), r.dataset.state]), only = all(".find [data-only]"); let state = "";
  const look = () => { const w = box.value.trim().toLowerCase().split(/\s+/); for (const [r, t, s] of rows) r.hidden = !(w.every(x => t.includes(x)) && (!state || s === state)); for (const g of all(".group")) if ($(".shelf", g)) g.hidden = !$(".shelf tbody tr:not([hidden])", g) };
  box.addEventListener("input", look); only.forEach(b => b.addEventListener("click", () => { state = b.dataset.only; only.forEach(x => x.setAttribute("aria-pressed", x === b)); look() }));
} }

// gold gleams only where somebody can see it
const seen = new IntersectionObserver(l => l.forEach(e => e.target.classList.toggle("lit", e.isIntersecting))); all(".gilt").forEach(g => seen.observe(g));
{ const links = new Map(all(".rail a").map(a => [a.hash.slice(1), a])); if (links.size) { const o = new IntersectionObserver(l => l.forEach(e => { if (e.isIntersecting) { all(".rail .here").forEach(x => x.classList.remove("here")); links.get(e.target.id)?.classList.add("here") } }), { rootMargin: "-35% 0px -60%" }); all(".part").forEach(s => o.observe(s)) } }

// Faces: one hidden canvas draws the line for all of them.
const seals = all(".seal").map(c => ({ c, g: c.getContext("2d"), grown: still ? 1 : 0, on: false, face: c.dataset.face, touch: [9, 9], to: [9, 9], push: 0, want: 0 }));
if (seals.length) {
  const faces = [...new Set(seals.map(s => s.face))], big = document.createElement("canvas"); let l = null, last = 0, due = false, play = null, busy = false;
  const ask = () => { if (!due && l) { due = true; requestAnimationFrame(frame) } };
  const paint = s => { const w = s.c.clientWidth; if (!w) return; if (s.grown > .16) s.c.parentElement.classList.add("reached"); Object.assign(l.s, { box: w, from: faces.indexOf(s.face), to: faces.indexOf(s.face), pen: 0, grown: s.grown, x: w / 2, y: w / 2, reach: w / 2 - 1, touch: s.touch, push: s.push }); l.draw(); if (s.c.width !== big.width) { s.c.width = big.width; s.c.height = big.height } else s.g.clearRect(0, 0, s.c.width, s.c.height); s.g.drawImage(big, 0, 0) };
  const frame = now => {
    due = false; const dt = Math.min(50, now - last || 16); last = now; let more = false;
    for (const s of seals) { if (!s.on) continue; let dirty = s.fresh; s.fresh = false;
      if (play && s === seals[0]) { const p = play.at(); if (p >= 1) { const q = play; play = null; q.end(); s.grown = 1; root.classList.remove("sings"); root.classList.add("named"); setTimeout(() => root.classList.remove("named"), 6200); sky.spell("زُروان", "Gulzar"); setTimeout(() => { if (!play) sky.listen(null) }, 6000) } else s.grown = Math.max(.0004, p); dirty = more = true }
      else if (s.grown < 1) { s.grown = Math.min(1, s.grown + dt / 2600 * (.35 + 1.3 * (1 - Math.abs(s.grown - .5)))); dirty = more = true }
      s.push += (s.want - s.push) * .14; s.touch = s.touch.map((v, i) => v + (s.to[i] - v) * .2); if (Math.abs(s.want - s.push) > .004 || s.want && Math.hypot(s.to[0] - s.touch[0], s.to[1] - s.touch[1]) > .002) dirty = more = true; if (dirty) paint(s) }
    if (more) ask(); root.dataset.drawn = seals.some(s => s.on && s.grown < 1) ? "" : "yes";
  };
  try { l = await line(big, faces.map(f => `/static/${f}.webp${stamp}`)) } catch (e) { console.warn(e) }
  if (l) {
    const o = new IntersectionObserver(x => { for (const e of x) { const s = seals.find(s => s.c === e.target); s.on = e.isIntersecting; s.fresh = true } ask() }, { rootMargin: "60px" }); seals.forEach(s => o.observe(s.c)); addEventListener("resize", () => { seals.forEach(s => s.fresh = true); ask() });
    if (!still) for (const s of seals) { const over = e => { if (e.pointerType === "touch") return; const r = s.c.getBoundingClientRect(); s.to = [(e.clientX - r.left) / r.width * 2 - 1, (e.clientY - r.top) / r.height * 2 - 1]; if (!s.want) s.touch = s.to; s.want = 1; ask() }, box = s.c.parentElement.classList.contains("face") ? s.c.parentElement : s.c; box.addEventListener("pointermove", over); box.addEventListener("pointerleave", () => { s.want = 0; ask() }) }
    const quiet = () => { play?.stop(); play = null; seals[0].grown = 1; seals[0].fresh = true; sky.listen(null); root.classList.remove("sings"); ask() };
    $(".needle")?.addEventListener("click", async () => { if (play) return quiet(); if (busy) return; busy = true; try { const { song } = await import("./song.js"); play = await song(`/static/${seals[0].face}.webp${stamp}`, l); sky.listen(play.ear); root.classList.add("sings") } catch (e) { console.warn(e) } busy = false; ask() });
    addEventListener("keydown", e => { if (e.key === "Escape" && play) quiet() });
  } else for (const s of seals) { const i = new Image(); i.src = `/static/${s.face}.webp${stamp}`; i.alt = s.c.getAttribute("aria-label"); i.className = "seal"; i.style.borderRadius = "50%"; s.c.replaceWith(i) }
}
if ($(".bench")) import("./bench.js" + stamp);
if ($(".races, .maker_, .heavens, .flow, .forge, .slab")) import("./live.js" + stamp);
