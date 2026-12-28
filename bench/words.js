const w = new Map(); for (let i = 0; i < 1000000; i++) { const k = `k${i % 1000}`; w.set(k, (w.get(k) ?? 0) + 1) } console.log(w.get("k7"))
