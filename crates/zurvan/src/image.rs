//! Built programs: the runtime, and behind it the machine code of the program, what the runtime has to know about it, and
//! the code for the reference engine, for a computer that does not run ours. No linker and nothing else has to be installed.
use crate::{exec::Exec, ir::*, opt, rt, run::{Engine, Loaded}, x64::{self, Code}};
use serde::{Deserialize, Serialize};
use std::{io::{Read, Seek, SeekFrom, Write}, path::Path};
const MARK: &[u8; 16] = b"ZURVAN-PROGRAM-2"; const TAIL: u64 = 40;
#[derive(Serialize, Deserialize)] struct Head { made_by: String, at: Vec<u32>, ways: Vec<u32>, prog: IProg }

/// Machine code knows places inside the runtime, so both must come from the same version.
fn fingerprint() -> String { use sha2::Digest; let mut h = sha2::Sha256::new(); for x in rt::TABLE.iter() { h.update(x.0); h.update([0]) } h.update(format!("{:?}", [rt::C_TRAP, rt::C_LIMIT, rt::C_TABLE, rt::C_OUT, rt::C_STRS, rt::C_POKE, rt::C_NATIVE, rt::C_SP, rt::C_PARKED, rt::C_GO, rt::C_ENTRY, rt::C_RESULT, rt::C_REAL, rt::C_NOW, rt::C_HELP, rt::C_MORE, rt::P_FREE, rt::P_USED])); format!("{} {}", env!("CARGO_PKG_VERSION"), crate::native::hex(&h.finalize()[..8])) }
// The compiler carries the small runtimes at its own end: two packed files, their sizes, and a mark.
const BUNDLE: &[u8; 16] = b"ZURVAN-RUNTIMES1";
fn behind(b: &[u8]) -> Option<[usize; 3]> { let n = b.len().checked_sub(32)?; if &b[n + 16..] != BUNDLE { return None } let size = |i: usize| u64::from_le_bytes(b[n + 8 * i..n + 8 * i + 8].try_into().unwrap()) as usize; let two = n.checked_sub(size(1))?; Some([two.checked_sub(size(0))?, two, n]) }
/// The file without what is behind it.
pub fn alone(mut b: Vec<u8>) -> Vec<u8> { if let Some([at, ..]) = behind(&b) { b.truncate(at) } b }
pub fn bundle(b: Vec<u8>, linux: &[u8], windows: &[u8]) -> Vec<u8> { let mut b = alone(b); let mut sizes = vec![]; for x in [linux, windows] { let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::best()); z.write_all(x).unwrap(); let z = z.finish().unwrap(); sizes.extend((z.len() as u64).to_le_bytes()); b.extend(z) } b.extend(sizes); b.extend(BUNDLE); b }
/// The small runtime out of the compiler `me`, when this program needs nothing that only the full one has.
#[cfg(feature = "full")] pub fn small(me: &[u8], windows: bool, p: &IProg) -> Option<Vec<u8>> {
    let [a, b, n] = behind(me)?; let keep = opt::used(p); if p.fns.iter().zip(&keep).filter(|x| *x.1).flat_map(|x| x.0.blocks.iter().flatten()).any(|i| matches!(i, I::Rt(_, f, ..) if !rt::is_small(rt::TABLE[*f as usize].0))) { return None }
    let mut o = vec![]; flate2::read::GzDecoder::new(if windows { &me[b..n] } else { &me[a..b] }).read_to_end(&mut o).ok()?; Some(o)
}
/// The runtime `base` with the program at its end.
pub fn write(mut base: Vec<u8>, mut p: IProg) -> Result<Vec<u8>, String> {
    p.tests.clear(); let keep = opt::used(&p); for (f, k) in p.fns.iter_mut().zip(&keep) { if !k { f.blocks.clear() } }
    let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); let slow = z.write_all(&serde_json::to_vec(&p).map_err(|e| e.to_string())?).and_then(|_| z.finish()).map_err(|e| e.to_string())?;
    opt::optimize(&mut p); let keep = opt::used(&p); let c = x64::compile(&p, &keep)?; for f in &mut p.fns { f.blocks.clear() }
    let head = serde_json::to_vec(&Head { made_by: fingerprint(), at: c.at, ways: c.ways, prog: p }).map_err(|e| e.to_string())?;
    let sizes = [c.bytes.len(), slow.len(), head.len()]; base.extend(c.bytes); base.extend(slow); base.extend(head); for n in sizes { base.extend((n as u64).to_le_bytes()) } base.extend(MARK); Ok(base)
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
