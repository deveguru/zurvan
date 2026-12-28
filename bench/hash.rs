fn main() {
    let data: Vec<u8> = (0..1000000i64).map(|i| (i * 7 % 251) as u8).collect();
    let mut h: u32 = 2166136261;
    for _ in 0..60 { for b in &data { h = (h ^ *b as u32).wrapping_mul(16777619) } }
    println!("{h}")
}
