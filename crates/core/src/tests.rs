//! Long random work against a simple model of the same thing. In a debug build freed memory is overwritten, so using it shows.
extern crate std;
use crate::*;
use std::{collections::HashMap, format, string::String, vec, vec::Vec};
struct R(u64);
impl R { fn n(&mut self, m: u64) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; (self.0 >> 11) % m } }

#[test] fn classes_fit() { for s in 0..=SMALL { let r = Heap::room(s); assert!(r >= s && (s < 9 || r < s * 5 / 4 + 9), "{s} {r}"); assert_eq!(class(r.max(1)), class(s.max(1))) } }
#[test] fn blocks_never_overlap() {
    let (mut h, mut r) = (Heap::new((1, 2)), R(7)); let mut have: Vec<(*mut u8, usize, u8)> = vec![];
    for i in 0..200_000u64 {
        if have.is_empty() || r.n(100) < if i / 20_000 % 2 == 0 { 60 } else { 40 } { let n = if r.n(20) == 0 { r.n(9000) } else { r.n(200) } as usize; let p = h.alloc(n); assert_eq!(p as usize % 8, 0); let c = i as u8; unsafe { p.write_bytes(c, n) } have.push((p, n, c)) }
        else { let k = r.n(have.len() as u64) as usize; let (mut p, mut n, c) = have.swap_remove(k); let ok = |p: *mut u8, n| unsafe { std::slice::from_raw_parts(p, n) }.iter().all(|x| *x == c); assert!(ok(p, n)); if r.n(4) == 0 { let m = r.n(5000) as usize; p = unsafe { h.resize(p, n, m) }; assert!(ok(p, n.min(m))); n = m } unsafe { h.free(p, n) } }
    }
    assert_eq!(h.live(), have.len() as i64); for (p, n, _) in have { unsafe { h.free(p, n) } } assert_eq!(h.live(), 0); assert!(h.held() < 60 * PAGE, "{}", h.held());
}
#[test] fn maps_like_a_model() {
    for (seed, few) in [(1, 6), (2, 40), (3, 3000)] { for by_text in [false, true] {
        let (mut h, mut r) = (Heap::new((seed, 99)), R(seed * 77 + 1)); let mut m = h.map(by_text, true, 0); let mut order: Vec<u64> = vec![]; let mut want: HashMap<u64, u64> = HashMap::new(); let mut old: Vec<(u64, usize)> = vec![];
        for i in 0..40_000u64 {
            let n = r.n(few); let name = format!("key {n} {}", "x".repeat(n as usize % 30)); let k = if by_text { h.str(&name) } else { n };
            match r.n(10) {
                0..=4 => { let v = h.str(&format!("{i}")); m = h.uniq(m); let was = h.map_put(m, k, v); assert_eq!(was.is_some(), want.contains_key(&n)); if let Some(w) = was { h.release(w) } if want.insert(n, i).is_none() { order.push(n) } }
                5..=7 => { m = h.uniq(m); let was = h.map_remove(m, key(m, k)); assert_eq!(was.is_some(), want.remove(&n).is_some()); if let Some(w) = was { h.release(w) } order.retain(|x| *x != n) }
                _ => { let v = h.map_get(m, key(m, k)); assert_eq!(v.map(|v| String::from(text(v))), want.get(&n).map(|v| format!("{v}"))) }
            }
            if by_text { h.release(k) }
            if i % 5000 == 77 { old.push((dup(m), map_len(m))) } // a second owner: the map must be copied before the next change
            if i % 997 == 0 { let got: Vec<String> = pairs(m).map(|(_, v)| String::from(text(v))).collect(); assert_eq!(got, order.iter().map(|k| format!("{}", want[k])).collect::<Vec<_>>()); assert_eq!(map_len(m), want.len()) }
        }
        for (o, n) in old { assert_eq!(pairs(o).count(), n); h.release(o) } h.release(m); assert_eq!(h.live(), 0);
    } }
}
#[test] fn aimed_keys_stay_fast() {
    // whoever knows the secret numbers can look for keys that collide; the map must notice and change its hash
    let seed = (0x1234_5678_9abc_def0, 0xfedc_ba98_7654_3211); let mut h = Heap::new(seed); let m = h.map(false, false, 0);
    let bad: Vec<u64> = (0u64..).filter(|i| crate::map::hash_of(Key::I(*i), seed, false) & 4095 == 7).take(400).collect();
    for (i, k) in bad.iter().enumerate() { h.map_put(m, *k, i as u64); } assert!(crate::map::uses_sip(m)); for (i, k) in bad.iter().enumerate() { assert_eq!(h.map_get(m, Key::I(*k)), Some(i as u64)) }
}
#[test] fn ordinary_keys_keep_the_fast_hash() {
    for s in 0..6u64 { let mut h = Heap::new((s.wrapping_mul(0x9E37_79B9_7F4A_7C15), (!s).wrapping_mul(77))); for step in [1u64, 2, 8, 1000, 4096, 1 << 24, 1 << 32, 1 << 40, 0x0101_0101] {
        let m = h.map(false, false, 0); for i in 0..60_000u64 { h.map_put(m, i.wrapping_mul(step), i); } assert!(!crate::map::uses_sip(m), "{s} {step}"); assert_eq!(map_len(m), 60_000); h.release(m)
    }
    let m = h.map(true, false, 0); for i in 0..60_000u64 { let k = h.str(&format!("user:{i}")); h.map_put(m, k, i); h.release(k) } assert!(!crate::map::uses_sip(m)) }
}
#[test] fn lists_of_every_size() {
    let mut r = R(5); for e in 0..7u8 {
        let mut h = Heap::new((3, 4)); let mut l = h.list(e, false, 0); let mut want: Vec<u64> = vec![]; let kinds = [IK::I64, IK::U8, IK::I8, IK::U16, IK::I16, IK::U32, IK::I32]; let k = kinds[e as usize]; assert_eq!(k.elem(), e);
        for i in 0..20_000 {
            let x = k.wrap(r.n(u64::MAX) << 11 ^ r.n(5000)); let n = want.len() as u64;
            match r.n(12) { 0..=5 => { h.push(l, x); want.push(x) } 6 => assert_eq!(h.pop(l), want.pop()), 7 => { let p = r.n(n + 1) as usize; h.insert(l, p, x); want.insert(p, x) } 8 if n > 0 => { let p = r.n(n) as usize; assert_eq!(h.remove(l, p), want.remove(p)) } 9 if n > 0 => { let p = r.n(n) as usize; let o = dup(l); l = h.uniq(l); set_at(l, p, x); assert_eq!(elems(o).collect::<Vec<_>>(), want); h.release(o); want[p] = x }
                10 => { h.reverse(l); want.reverse() } _ if n > 0 => { let (a, b) = (r.n(n) as usize, r.n(n) as usize); let (a, b) = (a.min(b), a.max(b)); let s = h.slice(l, a, b); assert_eq!(elems(s).collect::<Vec<_>>(), want[a..b]); if n < 500 { h.append(l, s); want.extend_from_within(a..b) } h.release(s) } _ => {} }
            if i % 500 == 0 { assert_eq!(elems(l).collect::<Vec<_>>(), want) }
        }
        h.release(l); assert_eq!(h.live(), 0)
    }
}
#[test] fn texts_grow() {
    let (mut h, mut r) = (Heap::new((3, 4)), R(9)); for _ in 0..300 { let mut want = String::new(); let mut v = h.str(""); for _ in 0..60 { let s: String = (0..r.n(40)).map(|_| if r.n(30) == 0 { 'ژ' } else { (b'a' + r.n(26) as u8) as char }).collect(); if r.n(8) == 0 { let o = dup(v); v = h.uniq(v); h.push_str(v, s.as_bytes()); assert_eq!(text(o), want); h.release(o) } else { h.push_str(v, s.as_bytes()) } want.push_str(&s); if r.n(3) == 0 { assert_eq!(ascii(v), want.is_ascii()) } assert_eq!(text(v), want) } h.release(v) } assert_eq!(h.live(), 0)
}
#[test] fn records_and_parcels() {
    let mut h = Heap::new((3, 4)); for n in [0, 1, 5, 31, 32, 33, 40, 64] {
        let f: Vec<u64> = (0..n).map(|i| if i % 3 == 0 { h.str(&format!("t{i}")) } else { i }).collect(); let mask = (0..n).filter(|i| i % 3 == 0).fold(0u64, |m, i| m | 1 << i); let v = h.rec(9, mask, &f); assert_eq!(rec_mask(v), mask);
        let two = dup(v); let c = h.uniq(two); assert_ne!(c, v); h.release(v); let mut g = Heap::new((8, 8)); let p = pack(c, &|| false); let w = g.unpack(&p); h.release(c); assert_eq!(h.live(), 0);
        for (i, x) in fields(w).iter().enumerate() { if i % 3 == 0 { assert_eq!(text(*x), format!("t{i}")) } else { assert_eq!(*x, i as u64) } } g.release(w); assert_eq!(g.live(), 0)
    }
}
#[test] fn long_chains_and_sudden_ends() {
    let mut h = Heap::new((3, 4)); let mut v = 1; for _ in 0..1_000_000 { v = h.rec(1, heap(v) as u64, &[v]) } h.release(v); assert_eq!(h.live(), 0); assert!(h.held() < 100 * PAGE, "{}", h.held());
    for _ in 0..1000 { let s = h.str("left behind"); h.rec(0, 1, &[s]); } h.alloc(100_000); assert_eq!(h.live(), 2001); h.clear(); assert_eq!(h.live(), 0); let s = h.str("again"); assert_eq!(text(s), "again")
}
#[test] fn fixed_texts_are_never_freed() { let f = Fixed::new(["one", "دو"].into_iter()); let mut h = Heap::new((1, 1)); for _ in 0..10 { h.release(f.all[0]) } let c = h.uniq(dup(f.all[1])); h.push_str(c, b"!"); assert_eq!((text(f.all[0]), text(f.all[1]), text(c)), ("one", "دو", "دو!")); h.release(c); assert_eq!(h.live(), 0) }
#[test] fn too_many_owners() { let mut h = Heap::new((1, 1)); let v = h.str("x"); obj(v).rc = i32::MAX; dup(v); assert!(obj(v).rc < 0); h.release(v); h.release(v); assert_eq!(text(v), "x") }
#[test] fn texts_from_pieces() {
    let mut h = Heap::new((1, 2)); let types = [RT::Str, RT::Int(IK::I64), RT::Int(IK::U64), RT::F64]; let mut ns = vec![0i64, 9, 10, 99, 100, 101, 1 << 32, i64::MAX, i64::MIN, -1, -10]; let mut p = 1i64; for _ in 0..18 { p *= 10; ns.extend([p - 1, p, p + 1, -p]) }
    for n in ns { let mut s = alloc::string::String::new(); digits(&mut s, n); assert_eq!(s, format!("{n}")); for k in 0..20 { let t = &"abcdefghijklmnopqrst"[..k]; let v = h.str(t); let r = h.join(&types, &[v, 0, n as u64, 1, v, 0, n as u64, 2]).unwrap(); assert_eq!(text(r), format!("{t}{n}{t}{}", n as u64)); assert_eq!(h.join(&types, &[v, 3]), None) } }
    let long = h.str(&"y".repeat(2000)); assert_eq!(h.join(&types, &[long, 0, long, 0]), None);
}
