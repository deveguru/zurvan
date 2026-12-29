// What moves by itself: the race, the box of pieces, the sky of the libraries, and light under the pointer.
const $ = (s, r = document) => r.querySelector(s), all = (s, r = document) => [...r.querySelectorAll(s)], root = document.documentElement, still = matchMedia("(prefers-reduced-motion: reduce)").matches, fa = root.lang === "fa";

// Light under the pointer, on every slab
if (!still) document.addEventListener("pointermove", e => { const s = e.target.closest?.(".slab"); if (!s) return; const r = s.getBoundingClientRect(); s.style.setProperty("--mx", `${e.clientX - r.left}px`); s.style.setProperty("--my", `${e.clientY - r.top}px`) }, { passive: true });

// Things begin to move when somebody sees them
const seen = new IntersectionObserver(l => l.forEach(e => e.target.classList.toggle("moves", e.isIntersecting)), { rootMargin: "0px 0px -8%" }); all(".flow, .forge, .tiles, .maker_").forEach(x => seen.observe(x));

// The race: every bar grows with the same speed and stops at its own time, as it was measured
const races = $(".races"); if (races) {
  let run = 0; const off = new Set();
  const go = f => { const id = ++run, bars = all(".run_", f), most = +f.dataset.most; if (still) return bars.forEach(b => b.style.setProperty("--p", 1)); f.classList.add("racing"); bars.forEach(b => { b.classList.remove("won"); b.style.setProperty("--p", 0) }); const t0 = performance.now(), all_ = 2600;
    const step = now => { if (id !== run) return bars.forEach(b => b.style.setProperty("--p", 1)); const at = (now - t0) / all_ * most; let left = false; for (const b of bars) { const v = +b.dataset.v || 1e-9; b.style.setProperty("--p", Math.min(1, at / v)); if (at < v) left = true; else b.classList.add("won") } if (left) requestAnimationFrame(step); else { bars.forEach(b => b.style.setProperty("--p", 1)); f.classList.remove("racing") } }; requestAnimationFrame(step) };
  const open = () => $(".pane.on .race", races), first = new IntersectionObserver(l => { if (l.some(e => e.isIntersecting)) { first.disconnect(); go(open()) } }, { threshold: .25 }); first.observe($(".track", races));
  $(".again", races).addEventListener("click", () => go(open())); all("[role=tab]", races).forEach(t => t.addEventListener("click", () => go(open())));
  all(".legend button", races).forEach(b => b.addEventListener("click", () => { const t = b.dataset.team; off.has(t) ? off.delete(t) : off.size < 3 && off.add(t); all(".legend button", races).forEach(x => x.setAttribute("aria-pressed", !off.has(x.dataset.team))); all("[data-team]:not(button)", races).forEach(x => x.hidden = off.has(x.dataset.team)) }));
  const tip = document.createElement("div"); tip.className = "tip"; tip.setAttribute("role", "status"); document.body.append(tip);
  const show = (b, x, y) => { tip.textContent = b.dataset.tip; tip.classList.add("on"); tip.style.left = `${Math.min(innerWidth - tip.offsetWidth - 8, Math.max(8, x + 14))}px`; tip.style.top = `${y - 40}px` };
  races.addEventListener("pointermove", e => { const b = e.target.closest(".run_"); b ? show(b, e.clientX, e.clientY) : tip.classList.remove("on") }); races.addEventListener("pointerleave", () => tip.classList.remove("on"));
  races.addEventListener("focusin", e => { const b = e.target.closest(".run_"); if (b) { const r = b.getBoundingClientRect(); show(b, r.left + 40, r.top) } }); races.addEventListener("focusout", () => tip.classList.remove("on"));
}

// The box of pieces writes its own command
const box = $(".maker_"); if (box) {
  const b = all("[data-piece]", box), code = $(".orders .cmd code", box), copy = $(".orders [data-copy]", box), on = x => x.getAttribute("aria-pressed") === "true";
  const look = () => { const have = b.filter(on).map(x => x.dataset.piece), ask = have.filter(n => !b.some(x => on(x) && x.dataset.brings.split(" ").includes(n))); const s = `zurvan new my-site --with ${ask.join(",") || "page"} --lang ${box.dataset.lang}`; code.textContent = s; if (copy) copy.dataset.copy = s; all("[data-for]", box).forEach(m => m.classList.toggle("in", have.includes(m.dataset.for))) };
  b.forEach(x => x.addEventListener("click", () => { const want = !on(x); x.setAttribute("aria-pressed", want); if (want) x.dataset.brings.split(" ").filter(Boolean).forEach(n => b.find(y => y.dataset.piece === n).setAttribute("aria-pressed", true)); else { let more = true; while (more) { more = false; for (const y of b) if (on(y) && y.dataset.brings.split(" ").filter(Boolean).some(n => !on(b.find(z => z.dataset.piece === n)))) { y.setAttribute("aria-pressed", false); more = true } } } look() })); look();
}

// The sky: groups are constellations, a library is a star
const sky = $(".heavens canvas"); if (sky) {
  const g = sky.getContext("2d"), says = $(".heavens .star"), rows = all(".shelf tbody tr").map(r => ({ el: r, group: r.dataset.group || "", state: r.dataset.state, name: r.cells[0]?.textContent.trim() ?? "", use: r.cells[1]?.textContent.trim() ?? "" })), names = [...new Set(rows.map(r => r.group))];
  let w = 0, h = 0, near = null, live = false, due = false; const rnd = n => { const x = Math.sin(n * 127.1 + 11.7) * 43758.5453; return x - Math.floor(x) };
  const place = () => { const d = Math.min(2, devicePixelRatio || 1); w = sky.clientWidth; h = sky.clientHeight; sky.width = w * d; sky.height = h * d; g.setTransform(d, 0, 0, d, 0, 0); const cols = w > 900 ? 5 : w > 560 ? 3 : 2, lines = Math.ceil(names.length / cols), cw = w / cols, ch = h / lines;
    names.forEach((n, i) => { const r = rows.filter(x => x.group === n), cx = (i % cols + .5) * cw, cy = (Math.floor(i / cols) + .56) * ch; r.forEach((s, k) => { const a = k * 2.39996 + i, m = Math.sqrt((k + .6) / r.length); s.x = cx + Math.cos(a) * m * cw * .4 + (rnd(i * 99 + k) - .5) * 9; s.y = cy + Math.sin(a) * m * ch * .33 + (rnd(i * 57 + k) - .5) * 7; s.t = rnd(i + k * 3.3) * 6.28 }); r.cx = cx; // a tree that joins neighbours with the shortest lines
      const inn = r.slice(0, 1), out = r.slice(1), joins = []; while (out.length) { let b = null, d = 1e9; for (const p of inn) for (const q of out) { const x = Math.hypot(p.x - q.x, p.y - q.y); if (x < d) { d = x; b = [p, q] } } joins.push(b); inn.push(b[1]); out.splice(out.indexOf(b[1]), 1) }
      names[n] = { cx, cy: cy - ch * .42, joins } }) };
  const draw = now => { due = false; g.clearRect(0, 0, w, h); const t = now / 1000;
    for (const n of names) { const { cx, cy, joins } = names[n], hot = near && near.group === n; g.strokeStyle = hot ? "#f2bd4b88" : "#a884f03a"; g.lineWidth = 1; g.beginPath(); for (const [p, q] of joins) { g.moveTo(p.x, p.y); g.lineTo(q.x, q.y) } g.stroke(); g.fillStyle = hot ? "#f2bd4b" : "#c5b3e0"; g.font = `500 ${w < 560 ? 12 : 13.5}px ${getComputedStyle(root).getPropertyValue("--text")}`; g.textAlign = "center"; g.fillText(n, cx, cy + 4) }
    for (const s of rows) { const b = still ? 1 : .78 + .22 * Math.sin(t * 1.7 + s.t), big = s === near ? 7 : s.state === "ready" ? 3.7 : 3; g.globalAlpha = s.el.hidden ? .15 : s.state === "ready" ? b : .9; g.save(); g.translate(s.x, s.y); g.beginPath(); for (let i = 0; i < 8; i++) { const q = i % 2 ? big * .42 : big * 1.5, a = i * Math.PI / 4; g.lineTo(Math.cos(a) * q, Math.sin(a) * q) } g.closePath(); if (s.state === "ready") { g.shadowColor = "#ffb13c"; g.shadowBlur = s === near ? 22 : 9; g.fillStyle = "#ffe0a0"; g.fill() } else if (s.state === "part") { g.fillStyle = "#a884f0"; g.fill() } else { g.strokeStyle = "#a78fd0"; g.stroke() } g.restore() } g.globalAlpha = 1; if (live && !still) ask() };
  const ask = () => { if (!due) { due = true; setTimeout(() => requestAnimationFrame(draw), still ? 0 : 40) } }, word = { ready: fa ? "آماده" : "ready", part: fa ? "بخشی" : "in part", plan: fa ? "در نقشه" : "planned" };
  const find = e => { const r = sky.getBoundingClientRect(), x = e.clientX - r.left, y = e.clientY - r.top; let best = null, d = 26; for (const s of rows) { const q = Math.hypot(s.x - x, s.y - y); if (q < d) { d = q; best = s } } if (best !== near) { near = best; if (best) says.textContent = `${best.name}: ${best.use} (${word[best.state] ?? word.plan})`; ask() } };
  sky.addEventListener("pointermove", find); sky.addEventListener("pointerdown", find); sky.addEventListener("click", () => { if (near) { const box = $(".find input"); if (box) { box.value = near.name; box.dispatchEvent(new Event("input")) } } });
  new ResizeObserver(() => { place(); ask() }).observe(sky); new IntersectionObserver(l => { live = l.at(-1).isIntersecting; if (live) ask() }).observe(sky); $(".find input")?.addEventListener("input", ask);
}
