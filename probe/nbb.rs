struct Body { x: f64, y: f64, z: f64, vx: f64, vy: f64, vz: f64, m: f64 }
fn step(l: &mut Vec<Body>, dt: f64) {
    let n = l.len();
    for i in 0..n { for j in i + 1..n {
        let (dx, dy, dz) = (l[i].x - l[j].x, l[i].y - l[j].y, l[i].z - l[j].z); let d = dx * dx + dy * dy + dz * dz + 0.01; let f = dt / (d * d.sqrt());
        let (a, b) = (l[i].m * f, l[j].m * f); l[i].vx -= dx * b; l[i].vy -= dy * b; l[i].vz -= dz * b; l[j].vx += dx * a; l[j].vy += dy * a; l[j].vz += dz * a;
    } }
    for i in 0..n { l[i].x += dt * l[i].vx; l[i].y += dt * l[i].vy; l[i].z += dt * l[i].vz }
}
fn work() {
    let mut l: Vec<Body> = (0..std::hint::black_box(5)).map(|i| { let k = i as f64; Body { x: k * 1.5, y: 3.0 - k, z: k * k * 0.25, vx: 0.1 * k, vy: 0.2, vz: 0.05 * k, m: 1.0 + k } }).collect();
    for _ in 0..500000 { step(&mut l, 0.001) }
    let mut e = 0.0; for b in &l { e += b.m * (b.vx * b.vx + b.vy * b.vy + b.vz * b.vz) / 2.0 } std::hint::black_box(e);
}
fn main(){ let mut b=1e9f64; for _ in 0..7 { let t=std::time::Instant::now(); work(); b=b.min(t.elapsed().as_secs_f64()*1000.) } println!("rust {b:.2}") }
