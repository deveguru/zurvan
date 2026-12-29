//! The test runner: one test on one memory.
use crate::{ir::*, rt::*};

pub struct TestResult { pub name: String, pub at: String, pub ok: bool, pub msg: String, pub output: String, pub cached: bool, pub runs: u32 }
/// What has to be let go when a test ends, before its memory is counted: in a page, the functions it handed to the browser.
pub static mut AT_END: Option<fn(&mut Ctx)> = None;
fn once(c: &mut Ctx, t: &ITest, tape: &mut Tape) -> Result<(), String> {
    c.reset(); c.capture = Some(String::new()); tape.i = 0; let a: Vec<u64> = t.params.iter().map(|(ty, r)| c.gen_value(*ty, *r, tape, 0)).collect();
    let r = (c.call)(c, t.f, &a); if c.trap != 0 { return Err(if c.msg == "%assume" { "%assume".into() } else { format!("{} ({})", c.msg, c.place()) }) }
    if heap(r) && tag(r) == 1 { let mut s = String::new(); let (e, ty) = (fields(r)[0], c.prog().error_ty); c.show(&mut s, e, ty, true); return Err(format!("the test failed with an error: {s}")) }
    c.release(r); for (v, (ty, _)) in a.iter().zip(&t.params) { if c.prog().types[*ty as usize].is_ref() { c.release(*v) } }
    #[allow(static_mut_refs)] if let Some(f) = unsafe { AT_END } { f(c) }
    if c.leaked() != 0 { return Err(format!("internal error: {} objects were not freed", c.leaked())) } Ok(())
}
/// Runs one test, with many inputs when it takes any, and looks for the smallest one that fails.
pub fn run_test(mut c: Box<Ctx>, t: &ITest, runs: u32, seed: u64) -> TestResult { run_in(&mut c, t, runs, seed) }
pub fn run_in(c: &mut Ctx, t: &ITest, runs: u32, seed: u64) -> TestResult {
        let mut res = TestResult { name: t.name.clone(), at: t.at.clone(), ok: true, msg: String::new(), output: String::new(), cached: false, runs: 0 };
        let (mut skipped, n) = (0, if t.params.is_empty() { 1 } else { runs });
        while res.runs < n {
            let mut tape = Tape { v: vec![], i: 0, rng: (seed + res.runs as u64 + skipped as u64 + 1).wrapping_mul(0x9E3779B97F4A7C15) | 1 };
            match once(c, t, &mut tape) {
                Ok(()) => res.runs += 1,
                Err(m) if m == "%assume" => { skipped += 1; if skipped > runs * 50 { res.ok = false; res.msg = "`assume` rejected almost every generated value".into(); break } }
                Err(m) => {
                    res.runs += 1; res.ok = false; res.msg = m; let used = tape.i;
                    if !t.params.is_empty() {
                        // shrink: shorter tapes and smaller numbers that still fail
                        let mut best = tape.v[..used].to_vec(); let mut left = 6000; let mut again = true;
                        let mut attempt = |v: Vec<u64>, best: &mut Vec<u64>, left: &mut i32, c: &mut Ctx| { if *left <= 0 || v == *best { return false } *left -= 1; let mut tp = Tape { v, i: 0, rng: 0 }; match once(c, t, &mut tp) { Err(m) if m != "%assume" => { let mut n = tp.v; n.truncate(tp.i); if n.len() < best.len() || n.len() == best.len() && n < *best { *best = n; res.msg = m; true } else { false } } _ => false } };
                        while again && left > 0 {
                            again = false; let mut w = best.len().max(1);
                            while w > 0 { let mut i = 0; while i + w <= best.len() { let mut v = best.clone(); v.drain(i..i + w); if attempt(v, &mut best, &mut left, c) { again = true } else { i += w } } w /= 2 }
                            // mistakes at every 25th number are missed by halving, so the small ones are simply tried in their order
                            for i in 0..best.len() { for k in 0..80 { if i >= best.len() || k << 4 | 3 >= best[i] && k > 0 && best[i] & 15 == 3 { break } let mut hit = false; for low in [0u64, 3] { let mut v = best.clone(); if i < v.len() && v[i] != k << 4 | low { v[i] = k << 4 | low; if attempt(v, &mut best, &mut left, c) { again = true; hit = true; break } } } if hit { break } } }
                            for i in 0..best.len() { if i >= best.len() { break } let mut v = best.clone(); v[i] = 0; if attempt(v, &mut best, &mut left, c) { again = true; continue }
                                // the low bits choose the kind of value, so shrink the rest and the kind separately
                                for sh in [4u32, 3, 0] { if i >= best.len() { break } let low = best[i] & ((1 << sh) - 1); let (mut lo, mut hi) = (0u64, best[i] >> sh); while lo < hi { let mid = lo + (hi - lo) / 2; let mut v = best.clone(); if i >= v.len() { break } v[i] = mid << sh | low; if attempt(v, &mut best, &mut left, c) { again = true; hi = mid } else { lo = mid + 1 } } for k in 0..low { let mut v = best.clone(); if i >= v.len() { break } v[i] = v[i] >> sh << sh | k; if attempt(v, &mut best, &mut left, c) { again = true; break } } } }
                        }
                        c.reset(); let mut tp = Tape { v: best, i: 0, rng: 0 }; let mut s = String::new(); for (i, (ty, r)) in t.params.iter().enumerate() { let v = c.gen_value(*ty, *r, &mut tp, 0); s.push_str(if i > 0 { ", " } else { "" }); c.show(&mut s, v, *ty, false) }
                        res.msg = format!("{}\n    smallest input that fails: ({s})", res.msg);
                    }
                    break;
                }
            }
        }
        res.output = c.capture.take().unwrap_or_default(); res
}
