const data = new Uint8Array(1000000); for (let i = 0; i < 1000000; i++) data[i] = i * 7 % 251
let h = 2166136261 | 0; for (let k = 0; k < 60; k++) for (let i = 0; i < data.length; i++) h = Math.imul(h ^ data[i], 16777619)
console.log(h >>> 0)
