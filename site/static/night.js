// The night behind the page: golden dust that drifts, and waves. While the line sings, the waves are its real sound.
export function night(still) {
  const c = document.createElement("canvas"); c.className = "night"; c.setAttribute("aria-hidden", "true"); document.body.prepend(c); const g = c.getContext("2d");
  let W = 0, H = 0, r = 1, dust = [], word = [], ear = null, buf = null, loud = 0, stir = 0, last = scrollY, px = -999, py = -999, before = 0, on = true;
  const mote = () => ({ x: Math.random() * W, y: Math.random() * H, z: .35 + Math.random() ** 2 * .9, a: Math.random() * 6.3, gold: Math.random() < .62, vx: 0, vy: 0 });
  // one soft round light for each colour, drawn once
  const spot = rgb => { const s = document.createElement("canvas"); s.width = s.height = 32; const q = s.getContext("2d"), f = q.createRadialGradient(16, 16, 0, 16, 16, 16); f.addColorStop(0, `rgba(${rgb},1)`); f.addColorStop(.22, `rgba(${rgb},.55)`); f.addColorStop(1, `rgba(${rgb},0)`); q.fillStyle = f; q.fillRect(0, 0, 32, 32); return s };
  const gold = spot("255,206,104"), violet = spot("168,120,255");
  const size = () => { r = Math.min(devicePixelRatio || 1, 1.5); if (W === innerWidth && Math.abs(H - innerHeight) < 120 && H) return; W = innerWidth; H = innerHeight; c.width = W * r; c.height = H * r; dust = Array.from({ length: Math.round(Math.min(120, W * H / 13000)) }, mote) };
  const waves = t => {
    if (ear) { ear.getFloatTimeDomainData(buf); let m = 0; for (const v of buf) m = Math.max(m, Math.abs(v)); loud += (Math.min(1, m * 2.4) - loud) * .12 } else loud *= .96;
    for (let k = 0; k < 6; k++) {
      const y0 = H * (.885 + k * .01), high = H * (.022 + k * .009) * (1 + stir * 1.6 + loud * 2.2), f = .0042 + k * .0011, warm = k % 3 === 0; g.beginPath();
      for (let x = 0; x <= W + 8; x += 8) {
        const e = Math.sin(Math.PI * x / W) ** 1.4, beat = .5 + .5 * Math.sin(x * .0021 - t * .23 + k); let y = Math.sin(x * f + t * (.32 + k * .05)) * .7 + Math.sin(x * f * 7.3 - t * (.9 + k * .11)) * .3 * beat;
        if (ear) y += buf[Math.floor(x / W * 900) + k * 12] * 2.6; g.lineTo(x, y0 + y * high * e) }
      g.strokeStyle = warm ? `rgba(242,189,75,${.30 + loud * .4})` : `rgba(150,104,240,${.26 + loud * .3})`; g.lineWidth = warm ? 1.3 : 1; g.stroke()
    }
  };
  const draw = now => {
    const t = now / 1000, dt = Math.min(.05, t - before || .016); before = t; size(); g.setTransform(r, 0, 0, r, 0, 0); g.clearRect(0, 0, W, H);
    const v = scrollY - last; last = scrollY; stir += (Math.min(1, Math.abs(v) / 60) - stir) * .06; waves(t); g.globalCompositeOperation = "lighter";
    for (const p of dust) {
      const a = Math.sin(p.x * .0031 + t * .11) + Math.cos(p.y * .0037 - t * .09); p.vx += (Math.cos(a * 2.2 + p.a) * 9 * p.z - p.vx) * dt; p.vy += (Math.sin(a * 2.2 + p.a) * 7 * p.z - 4 * p.z - p.vy) * dt;
      const dx = p.x - px, dy = p.y - py, d = dx * dx + dy * dy; if (d < 19600) { const n = Math.sqrt(d) + 1, k = (1 - n / 141) * 130 * dt; p.vx += dx / n * k - dy / n * k * .7; p.vy += dy / n * k + dx / n * k * .7 }
      p.x += p.vx * dt; p.y += p.vy * dt - v * .05 * p.z; if (p.x < -20) p.x = W + 20; if (p.x > W + 20) p.x = -20; if (p.y < -20) p.y = H + 20; if (p.y > H + 20) p.y = -20;
      const s = (5 + 11 * p.z) * (1 + loud * .6); g.globalAlpha = (.24 + .3 * Math.sin(t * .7 + p.a * 3) ** 2) * Math.min(1, p.z + .25); g.drawImage(p.gold ? gold : violet, p.x - s / 2, p.y - s / 2, s, s) }
    // the word: gathers, shines, blows away
    if (word.length) { const age = t - word.t; for (const p of word) { const k = Math.min(1, Math.max(0, age * .62 - p.late)), e = 1 - (1 - k) ** 4, out = Math.max(0, age - 5.6 - p.late * .5), x = p.x0 + (p.x - p.x0) * e + Math.sin(t * 1.3 + p.a) * 1.1 + out * out * 60 * Math.cos(p.a), y = p.y0 + (p.y - p.y0) * e - out * out * (50 + 30 * Math.sin(p.a)), s = 7 + 3 * Math.sin(p.a + t * 3); g.globalAlpha = Math.max(0, Math.min(1, k * 1.5) * (1 - out / 1.8)); g.drawImage(gold, x - s / 2, y - s / 2, s, s) } if (age > 8.2) word = [] }
    g.globalAlpha = 1; g.globalCompositeOperation = "source-over"; if (on && !still) requestAnimationFrame(draw)
  };
  if (!still) { addEventListener("pointermove", e => { px = e.clientX; py = e.clientY }, { passive: true }); document.addEventListener("visibilitychange", () => { const was = on; on = !document.hidden; if (on && !was) { before = 0; requestAnimationFrame(draw) } }) } else addEventListener("resize", () => requestAnimationFrame(draw));
  requestAnimationFrame(draw);
  return {
    listen(a) { ear = a; if (a) buf = new Float32Array(a.fftSize) },
    async spell(text, font) {
      try { await document.fonts.load(`400 200px ${font}`, text) } catch { }
      const q = document.createElement("canvas"); q.width = W; q.height = H; const f = q.getContext("2d", { willReadFrequently: true }), px = Math.min(W * .34, H * .5); f.font = `400 ${px}px ${font}`; f.textAlign = "center"; f.textBaseline = "middle"; f.fillText(text, W / 2, H / 2);
      const d = f.getImageData(0, 0, W, H).data, at = []; const step = Math.max(3, Math.round(px / 88)); for (let y = 0; y < H; y += step) for (let x = 0; x < W; x += step) if (d[(y * W + x) * 4 + 3] > 120) at.push([x, y]);
      word = at.slice(0, 7000).map(([x, y]) => { const a = Math.random() * 6.3, k = Math.random() * Math.max(W, H) * .7; return { x, y, x0: W / 2 + Math.cos(a) * k, y0: H / 2 + Math.sin(a) * k, a, late: Math.random() * .45 } }); word.t = performance.now() / 1000
    }
  }
}
