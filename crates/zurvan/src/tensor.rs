//! The heavy loops of `Tensor` (crates/zurvan/src/lib/tensor.zur): multiplying matrices, two tensors of different shapes
//! together, one tensor number by number, folding along an axis, summing back to a smaller shape, and moving axes. The library
//! keeps the shapes; here are only rows of numbers, so the same code serves the compiled program, the VM and the page.

/// Elements in a row of the shape after `axis`.
fn inner(shape: &[i64], axis: usize) -> usize { shape[axis + 1..].iter().product::<i64>() as usize }

/// `batch` products of an n×k and a k×m matrix; `sa` and `sb` are how far the next matrix of each side is (0: the same one).
pub fn matmul(a: &[f64], b: &[f64], batch: usize, n: usize, k: usize, m: usize, sa: usize, sb: usize) -> Vec<f64> {
    let mut out = vec![0.0; batch * n * m];
    // four rows of the answer at once, so that every row of b is read once for all four; the columns in blocks that stay in the cache
    let arow = |row: usize| { let (t, i) = (row / n, row % n); &a[t * sa + i * k..t * sa + i * k + k] };
    let rows = |out: &mut [f64], first: usize| {
        let count = out.len() / m.max(1); let mut r = 0;
        while r < count {
            let row = first + r; let mut take = (count - r).min(4);
            while take > 1 && (row + take - 1) / n != row / n { take -= 1 }
            let base = (row / n) * sb; let bb = &b[base..base + k * m]; let o = &mut out[r * m..(r + take) * m];
            if take == 4 {
                let (a0, a1, a2, a3) = (arow(row), arow(row + 1), arow(row + 2), arow(row + 3));
                let (o0, rest) = o.split_at_mut(m); let (o1, rest) = rest.split_at_mut(m); let (o2, o3) = rest.split_at_mut(m);
                let mut j0 = 0;
                while j0 < m {
                    let j1 = (j0 + 512).min(m);
                    let (q0, q1, q2, q3) = (&mut o0[j0..j1], &mut o1[j0..j1], &mut o2[j0..j1], &mut o3[j0..j1]);
                    for p in 0..k {
                        let (x0, x1, x2, x3) = (a0[p], a1[p], a2[p], a3[p]);
                        for ((((y, z0), z1), z2), z3) in bb[p * m + j0..p * m + j1].iter().zip(q0.iter_mut()).zip(q1.iter_mut()).zip(q2.iter_mut()).zip(q3.iter_mut()) {
                            *z0 += x0 * y; *z1 += x1 * y; *z2 += x2 * y; *z3 += x3 * y;
                        }
                    }
                    j0 = j1;
                }
            } else {
                for g in 0..take { let ar = arow(row + g); let og = &mut o[g * m..g * m + m]; for (p, &x) in ar.iter().enumerate() { if x != 0.0 { for (z, &y) in og.iter_mut().zip(&bb[p * m..p * m + m]) { *z += x * y } } } }
            }
            r += take;
        }
    };
    let work = batch * n * k * m;
    #[cfg(not(target_arch = "wasm32"))]
    if work >= 1 << 18 && m > 0 {
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(batch * n).max(1);
        let per = (batch * n).div_ceil(threads).next_multiple_of(4);
        std::thread::scope(|s| { for (c, part) in out.chunks_mut(per * m).enumerate() { let rows = &rows; s.spawn(move || rows(part, c * per)); } });
        return out
    }
    let _ = work; rows(&mut out, 0); out
}

fn op2(op: i64, x: f64, y: f64) -> f64 {
    match op { 0 => x + y, 1 => x - y, 2 => x * y, 3 => x / y, 4 => x.powf(y), 5 => x.max(y), 6 => x.min(y), 7 => (x > y) as i64 as f64, 8 => (x == y) as i64 as f64, 9 => (x >= y) as i64 as f64, _ => f64::NAN }
}
/// Two tensors together, number by number, after broadcasting both to the shape `out` (the library has checked that they fit).
pub fn zip(op: i64, a: &[f64], sa: &[i64], b: &[f64], sb: &[i64], out: &[i64]) -> Vec<f64> {
    if sa == sb { return a.iter().zip(b).map(|(&x, &y)| op2(op, x, y)).collect() }
    if b.len() == 1 { let y = b[0]; return a.iter().map(|&x| op2(op, x, y)).collect() }
    if a.len() == 1 { let x = a[0]; return b.iter().map(|&y| op2(op, x, y)).collect() }
    let r = out.len(); let pad = |s: &[i64]| { let mut p = vec![1i64; r - s.len()]; p.extend_from_slice(s); p };
    let (pa, pb) = (pad(sa), pad(sb));
    let steps = |p: &[i64]| { let mut st = vec![0usize; r]; let mut acc = 1usize; for i in (0..r).rev() { st[i] = if p[i] == 1 { 0 } else { acc }; acc *= p[i] as usize } st };
    let (ta, tb) = (steps(&pa), steps(&pb));
    let total: usize = out.iter().product::<i64>() as usize; let last = out.last().copied().unwrap_or(1) as usize;
    let mut o = Vec::with_capacity(total); let mut idx = vec![0usize; r];
    while o.len() < total {
        let (mut ia, mut ib) = (0, 0); for d in 0..r.saturating_sub(1) { ia += idx[d] * ta[d]; ib += idx[d] * tb[d] }
        let (la, lb) = if r > 0 { (ta[r - 1], tb[r - 1]) } else { (0, 0) };
        for j in 0..last { o.push(op2(op, a[ia + j * la], b[ib + j * lb])) }
        // the next row: count up the index from the second last axis
        let mut d = r.saturating_sub(1); while d > 0 { d -= 1; idx[d] += 1; if idx[d] < out[d] as usize { break } idx[d] = 0 }
        if r <= 1 { break }
    }
    o
}
/// One tensor number by number; `x` is the number of the operations that take one.
pub fn each(op: i64, a: &[f64], x: f64) -> Vec<f64> {
    let f: fn(f64, f64) -> f64 = match op {
        0 => |v, _| v.exp(), 1 => |v, _| v.ln(), 2 => |v, _| v.tanh(), 3 => |v, _| v.max(0.0), 4 => |v, _| 1.0 / (1.0 + (-v).exp()), 5 => |v, _| v.sqrt(),
        6 => |v, _| -v, 7 => |v, _| v.abs(), 8 => |v, x| v + x, 9 => |v, x| v * x, 10 => |v, x| v.powf(x), 11 => |v, _| (v > 0.0) as i64 as f64,
        12 => |v, _| v * v, 13 => |v, _| 1.0 / v, 14 => |v, _| v.sin(), 15 => |v, _| v.cos(), 16 => |v, x| v.max(x), 17 => |v, x| v.min(x),
        18 => |v, _| { let c = 0.7978845608028654 * (v + 0.044715 * v * v * v); 0.5 * v * (1.0 + c.tanh()) },
        19 => |v, _| { let c = 0.7978845608028654 * (v + 0.044715 * v * v * v); let t = c.tanh(); 0.5 * (1.0 + t) + 0.5 * v * (1.0 - t * t) * 0.7978845608028654 * (1.0 + 3.0 * 0.044715 * v * v) },
        20 => |v, x| (v * x).round() / x, _ => |_, _| f64::NAN };
    a.iter().map(|&v| f(v, x)).collect()
}
/// Folds the axis away: 0 sum, 1 largest, 2 where the largest is, 3 smallest.
pub fn fold(op: i64, a: &[f64], shape: &[i64], axis: usize) -> Vec<f64> {
    let (len, inn) = (shape[axis] as usize, inner(shape, axis)); let outer = a.len() / (len * inn).max(1);
    let mut o = Vec::with_capacity(outer * inn);
    for t in 0..outer { for j in 0..inn {
        let at = |i: usize| a[t * len * inn + i * inn + j];
        o.push(match op {
            0 => (0..len).map(at).sum(),
            1 => (0..len).map(at).fold(f64::NEG_INFINITY, f64::max),
            2 => { let (mut best, mut w) = (f64::NEG_INFINITY, 0); for i in 0..len { if at(i) > best { best = at(i); w = i } } w as f64 }
            _ => (0..len).map(at).fold(f64::INFINITY, f64::min),
        })
    } }
    o
}
/// Sums a tensor of the shape `from` back to the smaller shape `to` that was broadcast to it: the slope of broadcasting.
pub fn down(a: &[f64], from: &[i64], to: &[i64]) -> Vec<f64> {
    let r = from.len(); let mut p = vec![1i64; r - to.len()]; p.extend_from_slice(to);
    let total: usize = to.iter().product::<i64>() as usize; let mut o = vec![0.0; total];
    let mut st = vec![0usize; r]; let mut acc = 1usize; for i in (0..r).rev() { st[i] = if p[i] == 1 { 0 } else { acc }; acc *= p[i] as usize }
    let mut idx = vec![0usize; r];
    for &v in a { let mut at = 0; for d in 0..r { at += idx[d] * st[d] } o[at] += v; let mut d = r; while d > 0 { d -= 1; idx[d] += 1; if idx[d] < from[d] as usize { break } idx[d] = 0 } }
    o
}
/// The axes in a new order: axis i of the answer is axis `order[i]` of `a`.
pub fn permute(a: &[f64], shape: &[i64], order: &[i64]) -> Vec<f64> {
    let r = shape.len(); let mut st = vec![1usize; r]; for i in (0..r.saturating_sub(1)).rev() { st[i] = st[i + 1] * shape[i + 1] as usize }
    let ns: Vec<usize> = order.iter().map(|&o| shape[o as usize] as usize).collect(); let nst: Vec<usize> = order.iter().map(|&o| st[o as usize]).collect();
    let mut o = Vec::with_capacity(a.len()); let mut idx = vec![0usize; r];
    for _ in 0..a.len() { let mut at = 0; for d in 0..r { at += idx[d] * nst[d] } o.push(a[at]); let mut d = r; while d > 0 { d -= 1; idx[d] += 1; if idx[d] < ns[d] { break } idx[d] = 0 } }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loops() {
        assert_eq!(matmul(&[1., 2., 3., 4.], &[5., 6., 7., 8.], 1, 2, 2, 2, 0, 0), vec![19., 22., 43., 50.]);
        let big: Vec<f64> = (0..300 * 300).map(|i| (i % 7) as f64).collect(); let id: Vec<f64> = (0..300 * 300).map(|i| (i % 301 == 0) as i64 as f64).collect();
        assert_eq!(matmul(&big, &id, 1, 300, 300, 300, 0, 0), big);
        assert_eq!(zip(0, &[1., 2., 3., 4., 5., 6.], &[2, 3], &[10., 20., 30.], &[3], &[2, 3]), vec![11., 22., 33., 14., 25., 36.]);
        assert_eq!(zip(2, &[1., 2.], &[2, 1], &[1., 2., 3.], &[1, 3], &[2, 3]), vec![1., 2., 3., 2., 4., 6.]);
        assert_eq!(fold(0, &[1., 2., 3., 4., 5., 6.], &[2, 3], 0), vec![5., 7., 9.]);
        assert_eq!(fold(2, &[1., 9., 3., 4., 5., 6.], &[2, 3], 1), vec![1., 2.]);
        assert_eq!(down(&[1., 2., 3., 4., 5., 6.], &[2, 3], &[3]), vec![5., 7., 9.]);
        assert_eq!(down(&[1., 2., 3., 4., 5., 6.], &[2, 3], &[2, 1]), vec![6., 15.]);
        assert_eq!(permute(&[1., 2., 3., 4., 5., 6.], &[2, 3], &[1, 0]), vec![1., 4., 2., 5., 3., 6.]);
    }
}
