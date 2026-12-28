// The line is the groove of a record. The needle starts in the middle; how light the face is under it makes the note.
// The scale is Shur, with its quarter tones.
const SHUR = [0, 1.5, 3, 5, 7, 8, 10], STEP = .17, TIME = 17;
export async function song(face, shape) {
  const i = new Image(); i.src = face; await i.decode(); const c = document.createElement("canvas"); c.width = c.height = 200; const q = c.getContext("2d", { willReadFrequently: true }); q.drawImage(i, 0, 0, 200, 200); const d = q.getImageData(0, 0, 200, 200).data;
  // the same way as the line goes: `s` of its length
  const tone = s => { const k = Math.sqrt(s), a = k * shape.turns * 2 * Math.PI, x = Math.round(100 + Math.cos(a) * k * 99), y = Math.round(100 + Math.sin(a) * k * 99); return d[(Math.min(199, y) * 200 + Math.min(199, x)) * 4] / 255 };
  const A = new (window.AudioContext ?? window.webkitAudioContext)(), t0 = A.currentTime + .12, ear = A.createAnalyser(); ear.fftSize = 2048; const out = A.createGain(), limit = A.createDynamicsCompressor(); out.gain.value = .5; out.connect(limit); limit.connect(ear); ear.connect(A.destination);
  const room = A.createConvolver(), n = A.sampleRate * 2.6 | 0, wall = A.createBuffer(2, n, A.sampleRate); for (let k = 0; k < 2; k++) { const b = wall.getChannelData(k); for (let j = 0; j < n; j++) b[j] = (Math.random() * 2 - 1) * (1 - j / n) ** 3.2 } room.buffer = wall; const wet = A.createGain(); wet.gain.value = .34; room.connect(wet); wet.connect(out);
  const voice = (at, half, loud, long, kind = "triangle") => { const v = A.createGain(), f = 146.83 * 2 ** (half / 12); v.gain.setValueAtTime(0, at); v.gain.linearRampToValueAtTime(loud, at + .004); v.gain.exponentialRampToValueAtTime(.0004, at + long); v.connect(out); v.connect(room); for (const [m, g, c] of [[1, 1, -3], [1.0015, .8, 3], [2.003, .34, 0], [3.01, .13, 0]]) { const o = A.createOscillator(), w = A.createGain(); o.type = kind; o.frequency.value = f * m; o.detune.value = c; w.gain.value = g * .5; o.connect(w); w.connect(v); o.start(at); o.stop(at + long + .05) } };
  // a low string under everything
  for (const [f, g] of [[73.42, .10], [110, .055], [146.83, .03]]) { const o = A.createOscillator(), v = A.createGain(); o.type = "sine"; o.frequency.value = f; v.gain.setValueAtTime(0, t0); v.gain.linearRampToValueAtTime(g, t0 + 2.5); v.gain.setValueAtTime(g, t0 + TIME); v.gain.linearRampToValueAtTime(0, t0 + TIME + 5); o.connect(v); v.connect(out); v.connect(room); o.start(t0); o.stop(t0 + TIME + 5.1) }
  let was = -9; const all = Math.floor(TIME / STEP); for (let k = 0; k < all; k++) {
    const s = (k + .5) / all; let v = 0, lo = 1, hi = 0; for (let j = 0; j < 24; j++) { const x = tone(Math.min(.999, s + (j - 12) / 24 / all * .6)); v += x / 24; lo = Math.min(lo, x); hi = Math.max(hi, x) }
    const strong = k % 8 === 0, bend = hi - lo; if (!strong && (v < .05 || bend < .16 && k % 2)) continue; let p = Math.round(v * 12 + bend * 3); if (p === was) p += k % 3 - 1; was = p; const half = SHUR[(p % 7 + 7) % 7] + 12 * Math.floor(p / 7), at = t0 + k * STEP + (k % 2) * .018;
    voice(at, half, .13 + .13 * bend + (strong ? .07 : 0), 1.5); if (strong) voice(at, SHUR[[0, 3, 4, 0, 5, 3, 1, 0][k / 8 % 8]] - 12, .12, 2.6); if (bend > .8 && k % 4 === 2) voice(at + STEP / 2, half + 12, .05, .7)
  }
  [0, 7, 12, 15, 19, 24].forEach((h, k) => voice(t0 + TIME + k * .07, h, .17, 5)); await A.resume();
  return { ear, at: () => Math.max(0, A.currentTime - t0) / TIME, stop() { out.gain.linearRampToValueAtTime(0, A.currentTime + .35); setTimeout(() => A.close(), 500) }, end: () => setTimeout(() => A.state === "closed" || A.close(), 7000) }
}
