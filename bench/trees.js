const make = d => d === 0 ? null : [make(d - 1), make(d - 1)]
const count = t => t === null ? 1 : count(t[0]) + count(t[1]) + 1
let n = 0; for (let i = 0; i < 60; i++) n += count(make(16)); console.log(n)
