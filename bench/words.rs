use std::collections::HashMap;
fn main() { let mut w: HashMap<String, i64> = HashMap::new(); for i in 0..1000000 { let k = format!("k{}", i % 1000); *w.entry(k).or_insert(0) += 1 } println!("{}", w["k7"]) }
