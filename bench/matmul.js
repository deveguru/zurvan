function times(a, b, n) { const c = new Float64Array(n * n); for (let i = 0; i < n; i++) for (let k = 0; k < n; k++) { const x = a[i * n + k]; for (let j = 0; j < n; j++) c[i * n + j] += x * b[k * n + j] } return c }
const n = 300, a = new Float64Array(n * n).map((_, i) => (i % 17) / 3); let b = a.slice();
for (let r = 0; r < 4; r++) { b = times(a, b, n); for (let i = 0; i < n * n; i++) b[i] /= 1000 }
console.log(b.reduce((x, y) => x + y, 0).toFixed(6))
