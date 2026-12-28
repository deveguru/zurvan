enum T { Leaf, Node(Box<T>, Box<T>) }
fn make(d: i64) -> T { if d == 0 { T::Leaf } else { T::Node(Box::new(make(d - 1)), Box::new(make(d - 1))) } }
fn count(t: &T) -> i64 { match t { T::Leaf => 1, T::Node(a, b) => count(a) + count(b) + 1 } }
fn main() { let mut n = 0; for _ in 0..60 { n += count(&make(16)) } println!("{n}") }
