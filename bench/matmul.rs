fn times(a: &Vec<f64>, b: &Vec<f64>, n: i64) -> Vec<f64> {
    let mut c = vec![0.0; (n * n) as usize];
    for i in 0..n { for k in 0..n { let x = a[(i * n + k) as usize]; for j in 0..n { c[(i * n + j) as usize] += x * b[(k * n + j) as usize] } } }
    c
}
fn main() {
    let n = 300i64;
    let a: Vec<f64> = (0..n * n).map(|i| (i % 17) as f64 / 3.0).collect();
    let mut b = a.clone();
    for _ in 0..4 { b = times(&a, &b, n); for x in &mut b { *x /= 1000.0 } }
    println!("{:.6}", b.iter().sum::<f64>());
}
