function step(l, dt) {
  const n = l.length
  for (let i = 0; i < n; i++) for (let j = i + 1; j < n; j++) {
    const p = l[i], q = l[j], dx = p.x - q.x, dy = p.y - q.y, dz = p.z - q.z, d = dx * dx + dy * dy + dz * dz + 0.01, f = dt / (d * Math.sqrt(d)), a = p.m * f, b = q.m * f
    p.vx -= dx * b; p.vy -= dy * b; p.vz -= dz * b; q.vx += dx * a; q.vy += dy * a; q.vz += dz * a
  }
  for (const p of l) { p.x += dt * p.vx; p.y += dt * p.vy; p.z += dt * p.vz }
}
const l = [0, 1, 2, 3, 4].map(k => ({ x: k * 1.5, y: 3 - k, z: k * k * 0.25, vx: 0.1 * k, vy: 0.2, vz: 0.05 * k, m: 1 + k }))
for (let i = 0; i < 500000; i++) step(l, 0.001)
let e = 0; for (const b of l) e += b.m * (b.vx * b.vx + b.vy * b.vy + b.vz * b.vz) / 2; console.log(e.toFixed(9))
