function place(row, n, cols) { if (row === n) return 1; let found = 0; for (let c = 0; c < n; c++) { let ok = true; for (let r = 0; r < row; r++) { const d = cols[r] - c; if (d === 0 || d === row - r || d === r - row) { ok = false; break } } if (ok) { cols[row] = c; found += place(row + 1, n, cols) } } return found }
console.log(place(0, 11, new Array(11).fill(0)))
