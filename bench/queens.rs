fn place(row: i64, n: i64, cols: &mut Vec<i64>) -> i64 {
    if row == n { return 1 }
    let mut found = 0;
    for c in 0..n {
        let mut ok = true;
        for r in 0..row { let d = cols[r as usize] - c; if d == 0 || d == row - r || d == r - row { ok = false; break } }
        if ok { cols[row as usize] = c; found += place(row + 1, n, cols) }
    }
    found
}
fn main() { let mut cols = vec![0; 10]; println!("{}", place(0, 10, &mut cols)) }
