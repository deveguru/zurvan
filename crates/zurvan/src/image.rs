//! Built programs: the runtime, and behind it the machine code of the program, what the runtime has to know about it, and
//! the code for the reference engine, for a computer that does not run ours. No linker and nothing else has to be installed.
use crate::{exec::Exec, ir::*, opt, rt, run::{Engine, Loaded}, x64::{self, Code}};
use serde::{Deserialize, Serialize};
use std::{io::{Read, Seek, SeekFrom, Write}, path::Path};
const MARK: &[u8; 16] = b"ZURVAN-PROGRAM-2"; const TAIL: u64 = 40;
#[derive(Serialize, Deserialize)] struct Head { made_by: String, at: Vec<u32>, ways: Vec<u32>, prog: IProg }

/// Machine code knows places inside the runtime, so both must come from the same version.
fn fingerprint() -> String { use sha2::Digest; let mut h = sha2::Sha256::new(); for x in rt::TABLE.iter() { h.update(x.0); h.update([0]) } h.update(format!("{:?}", [rt::C_TRAP, rt::C_LIMIT, rt::C_TABLE, rt::C_OUT, rt::C_STRS, rt::C_POKE, rt::C_NATIVE, rt::C_SP, rt::C_PARKED, rt::C_GO, rt::C_ENTRY, rt::C_RESULT, rt::C_REAL, rt::C_NOW, rt::C_HELP, rt::C_MORE, rt::C_AVX, rt::P_FREE, rt::P_USED])); format!("{} {}", env!("CARGO_PKG_VERSION"), crate::native::hex(&h.finalize()[..8])) }
// The compiler carries the smaller runtimes at its own end: packed files (small for Linux, small for Windows, the smallest for
// Linux, and the same with less built in), their sizes, and a mark.
const BUNDLE: &[u8; 16] = b"ZURVAN-RUNTIMES1"; const PARTS: usize = 4;
fn behind(b: &[u8]) -> Option<[usize; PARTS + 1]> { let n = b.len().checked_sub(16 + 8 * PARTS)?; if &b[n + 8 * PARTS..] != BUNDLE { return None } let mut at = [n; PARTS + 1]; for i in (0..PARTS).rev() { at[i] = at[i + 1].checked_sub(u64::from_le_bytes(b[n + 8 * i..n + 8 * i + 8].try_into().unwrap()) as usize)? } Some(at) }
/// The file without what is behind it.
pub fn alone(mut b: Vec<u8>) -> Vec<u8> { if let Some([at, ..]) = behind(&b) { b.truncate(at) } b }
pub fn bundle(b: Vec<u8>, parts: [&[u8]; PARTS]) -> Vec<u8> { let mut b = alone(b); let mut sizes = vec![]; for x in parts { let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::best()); z.write_all(x).unwrap(); let z = z.finish().unwrap(); sizes.extend((z.len() as u64).to_le_bytes()); b.extend(z) } b.extend(sizes); b.extend(BUNDLE); b }
#[cfg(feature = "full")] fn part(me: &[u8], i: usize) -> Option<Vec<u8>> { let at = behind(me)?; let mut o = vec![]; flate2::read::GzDecoder::new(&me[at[i]..at[i + 1]]).read_to_end(&mut o).ok()?; Some(o) }
/// The finished program with the smallest runtime that has everything it needs; `None` when only the full one has it, or when the compiler `me` carries no others.
#[cfg(feature = "full")] pub fn lean(me: &[u8], windows: bool, p: &IProg) -> Option<Result<Vec<u8>, String>> {
    if !windows && std::env::var_os("ZURVAN_NO_MICRO").is_none() { for i in [3, 2] { if let Some(r) = part(me, i).and_then(|m| micro(&m, p)) { return Some(r) } } }
    let keep = opt::used(p); if p.fns.iter().zip(&keep).filter(|x| *x.1).flat_map(|x| x.0.blocks.iter().flatten()).any(|i| matches!(i, I::Rt(_, f, ..) if !rt::is_small(rt::TABLE[*f as usize].0))) { return None }
    part(me, windows as usize).map(|b| write(b, p.clone()))
}
/// The runtime `base` with the program at its end.
pub fn write(mut base: Vec<u8>, mut p: IProg) -> Result<Vec<u8>, String> {
    p.tests.clear(); let keep = opt::used(&p); for (f, k) in p.fns.iter_mut().zip(&keep) { if !k { f.blocks.clear() } }
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); let slow = z.write_all(&serde_json::to_vec(&p).map_err(|e| e.to_string())?).and_then(|_| z.finish()).map_err(|e| e.to_string())?;
    opt::optimize(&mut p); let keep = opt::used(&p); let c = x64::compile(&p, &keep)?; for f in &mut p.fns { f.blocks.clear() }
    let head = serde_json::to_vec(&Head { made_by: fingerprint(), at: c.at, ways: c.ways, prog: p }).map_err(|e| e.to_string())?;
    let sizes = [c.bytes.len(), slow.len(), head.len()]; base.extend(c.bytes); base.extend(slow); base.extend(head); for n in sizes { base.extend((n as u64).to_le_bytes()) } base.extend(MARK); Ok(base)
}
// ---- the smallest programs, for Linux: `crates/micro` with the machine code and the data as segments of their own
const CODE_AT: u64 = 0x1000_0000; const DATA_AT: u64 = 0x2000_0000;
/// What the smallest runtime says about itself: whether it fits to this compiler, and what it has built in.
#[cfg(feature = "full")] fn label(m: &[u8]) -> Option<Vec<&str>> {
    let at = m.windows(16).position(|w| w == b"ZURVAN-MICRO-001")?; let want = [rt::C_TRAP, rt::C_LIMIT, rt::C_TABLE, rt::C_OUT, rt::C_STRS, rt::C_POKE, rt::C_NATIVE, rt::C_SP, rt::C_PARKED, rt::C_GO, rt::C_ENTRY, rt::C_RESULT, rt::C_REAL, rt::C_NOW, rt::P_FREE, rt::P_USED, rt::C_HELP, rt::C_MORE, rt::C_AVX];
    for (i, w) in want.iter().enumerate() { if m.get(at + 24 + 4 * i..at + 28 + 4 * i)? != w.to_le_bytes() { return None } } let n = &m[at + 24 + 4 * want.len()..]; Some(std::str::from_utf8(&n[..n.iter().position(|b| *b == 0)?]).ok()?.lines().collect())
}
/// The whole program file, or `None` when the program needs more than the smallest runtime has.
#[cfg(feature = "full")] pub fn micro(m: &[u8], p: &IProg) -> Option<Result<Vec<u8>, String>> {
    let names = label(m)?; let mut p = p.clone(); p.tests.clear(); let main = p.main?; opt::optimize(&mut p); let keep = opt::used(&p); let mut map = vec![255u8; rt::TABLE.len()]; let (mut strs, mut sites) = (vec![false; p.strs.len()], vec![false; p.sites.len()]);
    for i in p.fns.iter().zip(&keep).filter(|x| *x.1).flat_map(|x| x.0.blocks.iter().flatten()) { match i { I::Rt(_, f, _, s) => { map[*f as usize] = names.iter().position(|n| *n == rt::TABLE[*f as usize].0)? as u8; if let Some(x) = sites.get_mut(*s as usize) { *x = true } } I::Str(_, s) => strs[*s as usize] = true, I::Arith(_, _, _, _, _, s) | I::Neg(_, _, _, s) | I::Conv(_, _, _, _, s) | I::At(_, _, _, s, _) | I::Chk(_, _, s) => if let Some(x) = sites.get_mut(*s as usize) { *x = true }, _ => {} } }
    Some((|| {
        let c = x64::compile(&p, &keep)?; let nf = c.at.len(); let mut d: Vec<u8> = vec![0; (4 + rt::HELPS + nf) * 8]; let n = |d: &mut Vec<u8>, x: usize| d.extend((x as u32).to_le_bytes()); let s = |d: &mut Vec<u8>, t: &str| { d.extend((t.len() as u32).to_le_bytes()); d.extend(t.as_bytes()) };
        n(&mut d, map.len()); d.extend(&map); n(&mut d, p.strs.len()); for (t, k) in p.strs.iter().zip(&strs) { s(&mut d, if *k { t } else { "" }) }
        n(&mut d, p.types.len()); for t in &p.types { match t { RT::Unit => n(&mut d, 0), RT::Bool => n(&mut d, 1), RT::Int(k) => { n(&mut d, 2); n(&mut d, rt::IK::ALL.iter().position(|x| x.0 == *k).unwrap()) } RT::F64 => n(&mut d, 3), RT::Str => n(&mut d, 4), RT::List(e) => { n(&mut d, 5); n(&mut d, *e as usize) } RT::Map(k, e) => { n(&mut d, 6); n(&mut d, *k as usize); n(&mut d, *e as usize) }
            RT::Adt { name, st, vars } => { n(&mut d, 7); s(&mut d, name); n(&mut d, *st as usize); n(&mut d, vars.len()); for (v, fs) in vars { s(&mut d, v); n(&mut d, fs.len()); for (f, t) in fs { s(&mut d, f); n(&mut d, *t as usize) } } } RT::Fn => n(&mut d, 8) } }
        n(&mut d, p.sites.len()); for (t, k) in p.sites.iter().zip(&sites) { s(&mut d, if *k { t } else { "" }) } n(&mut d, p.ops.len()); for t in &p.ops { s(&mut d, t) } n(&mut d, p.error_ty as usize); elf(m, c, main, d)
    })())
}
/// Linux maps whole pages, so a place in memory and a place in the file must agree below 4096. Nothing is filled up between.
#[cfg(feature = "full")] fn elf(m: &[u8], c: Code, main: u32, mut d: Vec<u8>) -> Result<Vec<u8>, String> {
    let u8_ = |b: &[u8], i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap()); let u2 = |i: usize| u16::from_le_bytes([m[i], m[i + 1]]) as usize; let bad = || "the smallest runtime is damaged".to_string(); if !m.starts_with(b"\x7fELF\x02\x01") || m.len() < 64 { return Err(bad()) }
    let (ph, count) = (u8_(m, 32) as usize, u2(56)); let mut segs: Vec<(u32, u64, &[u8], u64)> = vec![]; for i in 0..count { let h = m.get(ph + 56 * i..ph + 56 * i + 56).ok_or_else(bad)?; if h[0] == 1 && h[1..4] == [0; 3] { let (at, size) = (u8_(h, 8) as usize, u8_(h, 32) as usize); segs.push((h[4] as u32, u8_(h, 16), m.get(at..at + size).ok_or_else(bad)?, u8_(h, 40))) } }
    let total = segs.len() + 3; let mut o = m[..64].to_vec(); o[32..40].copy_from_slice(&64u64.to_le_bytes()); o[40..48].fill(0); o[56..58].copy_from_slice(&(total as u16).to_le_bytes()); o[58..64].fill(0); let mut heads = vec![]; let mut body: Vec<u8> = vec![]; let first = 64 + 56 * total;
    let mut head = |kind: u32, flags: u32, off: u64, at: u64, file: u64, mem: u64, align: u64| { heads.extend(kind.to_le_bytes()); heads.extend(flags.to_le_bytes()); for x in [off, at, at, file, mem, align] { heads.extend(x.to_le_bytes()) } };
    for (flags, at, b, mem) in &segs { while (first + body.len()) as u64 % 4096 != at % 4096 { body.push(0) } head(1, *flags, (first + body.len()) as u64, *at, b.len() as u64, *mem, 4096); body.extend(*b) }
    while (first + body.len()) % 16 != 0 { body.push(0) } let off = (first + body.len()) as u64; let code = CODE_AT + off % 4096; head(1, 5, off, code, c.bytes.len() as u64, c.bytes.len() as u64, 4096); body.extend(&c.bytes);
    let place = |i: usize| c.at.get(i).filter(|a| **a != x64::NONE).map_or(0, |a| code + *a as u64); let mut h = vec![d.len() as u64, c.at.len() as u64, place(main as usize), code + c.ways[x64::W_ENTER] as u64]; h.extend((0..rt::HELPS).map(|i| code + c.ways[x64::W_HELP + i] as u64)); h.extend((0..c.at.len()).map(place)); for (i, x) in h.iter().enumerate() { d[8 * i..8 * i + 8].copy_from_slice(&x.to_le_bytes()) }
    while (first + body.len()) % 16 != 0 { body.push(0) } let off = (first + body.len()) as u64; let data = DATA_AT + off % 4096; let l = body.windows(16).position(|w| w == b"ZURVAN-MICRO-001").ok_or_else(bad)?; body[l + 16..l + 24].copy_from_slice(&data.to_le_bytes()); head(1, 4, off, data, d.len() as u64, d.len() as u64, 4096); body.extend(&d); head(0x6474_e551, 6, 0, 0, 0, 0, 16); o.extend(heads); o.extend(body); Ok(o)
}
/// The program inside a file; `None` when it is the language itself.
pub fn read(p: &Path) -> Option<Result<Loaded, String>> {
    let mut f = std::fs::File::open(p).ok()?; let n = f.metadata().ok()?.len(); if n < TAIL { return None } f.seek(SeekFrom::Start(n - TAIL)).ok()?; let mut t = [0; TAIL as usize]; f.read_exact(&mut t).ok()?; if &t[24..] != MARK { return None }
    let size = |i: usize| u64::from_le_bytes(t[8 * i..8 * i + 8].try_into().unwrap()); let (code, slow, head) = (size(0), size(1), size(2)); let all = code.checked_add(slow)?.checked_add(head)?; if all > n - TAIL { return Some(Err("this program file is damaged".into())) }
    let mut part = |back: u64, len: u64| -> Result<Vec<u8>, String> { let mut b = vec![0; len as usize]; f.seek(SeekFrom::Start(n - TAIL - back)).and_then(|_| f.read_exact(&mut b)).map_err(|e| e.to_string())?; Ok(b) };
    Some((|| {
        let h: Head = serde_json::from_slice(&part(head, head)?).map_err(|_| "this program file is damaged".to_string())?; if h.made_by != fingerprint() { return Err("this program was built for another version of Zurvan; build it again".into()) }
        let c = Code { bytes: part(all, code)?, at: h.at, ways: h.ways }; if let Some(x) = Exec::new(&c) { return Ok(Loaded::ready(h.prog, x)) }
        let mut s = vec![]; flate2::read::GzDecoder::new(&part(slow + head, slow)?[..]).read_to_end(&mut s).map_err(|e| e.to_string())?; Loaded::new(serde_json::from_slice(&s).map_err(|e| e.to_string())?, Engine::Vm)
    })())
}
