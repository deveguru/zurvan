//! Parquet, the column files of Arrow, Spark, pandas and the data sets of Hugging Face: read with every encoding of a page
//! (PLAIN, dictionaries, RLE and bit-packing, DELTA_BINARY_PACKED, DELTA_LENGTH_BYTE_ARRAY, DELTA_BYTE_ARRAY,
//! BYTE_STREAM_SPLIT), pages of version 1 and 2, columns that may be missing, and Snappy, gzip, LZ4 and Zstandard;
//! written with PLAIN values, levels in RLE, and Snappy, gzip or no compression. Flat tables only: a column of lists or of
//! records says so by its name. The library side is in lib/formats.zur (`Parquet`).
use std::collections::BTreeMap;
use std::io::{Read, Write};

// ---- Thrift, the compact protocol of the metadata
#[derive(Clone, Debug)]
pub enum T { I(i64), D(f64), B(Vec<u8>), L(Vec<T>), S(BTreeMap<i16, T>), M(Vec<(T, T)>) }
impl T {
    fn get(&self, id: i16) -> Option<&T> { if let T::S(m) = self { m.get(&id) } else { None } }
    fn int(&self, id: i16) -> Option<i64> { if let Some(T::I(v)) = self.get(id) { Some(*v) } else { None } }
    fn text(&self, id: i16) -> Option<String> { if let Some(T::B(v)) = self.get(id) { Some(String::from_utf8_lossy(v).into_owned()) } else { None } }
    fn list(&self, id: i16) -> &[T] { if let Some(T::L(v)) = self.get(id) { v } else { &[] } }
}
struct Rd<'a> { b: &'a [u8], at: usize }
impl Rd<'_> {
    fn byte(&mut self) -> Result<u8, String> { let v = *self.b.get(self.at).ok_or("parquet: the metadata ends too early")?; self.at += 1; Ok(v) }
    fn var(&mut self) -> Result<u64, String> { let (mut v, mut s) = (0u64, 0); loop { let x = self.byte()?; if s < 64 { v |= ((x & 127) as u64) << s } if x & 128 == 0 { return Ok(v) } s += 7; if s > 70 { return Err("parquet: a number in the metadata is too long".into()) } } }
    fn zig(&mut self) -> Result<i64, String> { let v = self.var()?; Ok((v >> 1) as i64 ^ -((v & 1) as i64)) }
    fn take(&mut self, n: usize) -> Result<&[u8], String> { if self.at + n > self.b.len() { return Err("parquet: the metadata ends too early".into()) } let s = &self.b[self.at..self.at + n]; self.at += n; Ok(s) }
    fn value(&mut self, t: u8, depth: u32) -> Result<T, String> {
        if depth > 64 { return Err("parquet: the metadata is nested too deeply".into()) }
        Ok(match t {
            1 => T::I(1), 2 => T::I(0), 3 => T::I(self.byte()? as i8 as i64), 4 | 5 | 6 => T::I(self.zig()?),
            7 => T::D(f64::from_le_bytes(self.take(8)?.try_into().unwrap())),
            8 => { let n = self.var()? as usize; T::B(self.take(n)?.to_vec()) }
            9 | 10 => { let h = self.byte()?; let n = if h >> 4 == 15 { self.var()? as usize } else { (h >> 4) as usize }; let et = h & 15; if n > self.b.len() { return Err("parquet: a list in the metadata is too long".into()) }
                let mut v = Vec::with_capacity(n); for _ in 0..n { v.push(if et == 1 || et == 2 { T::I((self.byte()? == 1) as i64) } else { self.value(et, depth + 1)? }) } T::L(v) }
            11 => { let n = self.var()? as usize; let mut v = vec![]; if n > 0 { let h = self.byte()?; for _ in 0..n { let k = self.value(h >> 4, depth + 1)?; v.push((k, self.value(h & 15, depth + 1)?)) } } T::M(v) }
            12 => self.record(depth + 1)?,
            _ => return Err(format!("parquet: the metadata has an unknown kind {t}")),
        })
    }
    fn record(&mut self, depth: u32) -> Result<T, String> {
        let mut m = BTreeMap::new(); let mut last = 0i16;
        loop { let h = self.byte()?; if h == 0 { return Ok(T::S(m)) } let t = h & 15; let id = if h >> 4 == 0 { self.zig()? as i16 } else { last + (h >> 4) as i16 }; last = id; m.insert(id, self.value(t, depth)?); }
    }
}
#[derive(Default)]
struct Wr { b: Vec<u8>, last: Vec<i16> }
impl Wr {
    fn var(&mut self, mut v: u64) { loop { if v < 128 { self.b.push(v as u8); return } self.b.push((v as u8 & 127) | 128); v >>= 7 } }
    fn zig(&mut self, v: i64) { self.var(((v << 1) ^ (v >> 63)) as u64) }
    fn head(&mut self, id: i16, t: u8) { let l = *self.last.last().unwrap(); let d = id - l; if d > 0 && d <= 15 { self.b.push((d as u8) << 4 | t) } else { self.b.push(t); self.zig(id as i64) } *self.last.last_mut().unwrap() = id }
    fn i32(&mut self, id: i16, v: i64) { self.head(id, 5); self.zig(v) }
    fn i64(&mut self, id: i16, v: i64) { self.head(id, 6); self.zig(v) }
    fn bin(&mut self, id: i16, v: &[u8]) { self.head(id, 8); self.var(v.len() as u64); self.b.extend_from_slice(v) }
    fn begin(&mut self, id: i16) { self.head(id, 12); self.last.push(0) }
    fn end(&mut self) { self.b.push(0); self.last.pop(); }
    fn list(&mut self, id: i16, t: u8, n: usize) { self.head(id, 9); if n < 15 { self.b.push((n as u8) << 4 | t) } else { self.b.push(0xf0 | t); self.var(n as u64) } }
    fn item(&mut self) { self.last.push(0) }
}

// ---- compression
/// Snappy, as Parquet keeps it: the raw form, without frames.
pub fn unsnappy(s: &[u8]) -> Result<Vec<u8>, String> {
    let bad = || "parquet: the Snappy data is damaged".to_string(); let mut r = Rd { b: s, at: 0 }; let n = r.var().map_err(|_| bad())? as usize;
    if n > 1 << 31 { return Err(bad()) } let mut o: Vec<u8> = Vec::with_capacity(n); let mut i = r.at;
    while i < s.len() {
        let tag = s[i]; i += 1;
        match tag & 3 {
            0 => { let mut len = (tag >> 2) as usize; if len >= 60 { let k = len - 59; if i + k > s.len() { return Err(bad()) } len = s[i..i + k].iter().rev().fold(0, |a, &x| a << 8 | x as usize); i += k } len += 1; if i + len > s.len() { return Err(bad()) } o.extend_from_slice(&s[i..i + len]); i += len }
            t => { let (len, off) = match t { 1 => { if i >= s.len() { return Err(bad()) } let v = (((tag >> 2) & 7) as usize + 4, ((tag >> 5) as usize) << 8 | s[i] as usize); i += 1; v }
                    2 => { if i + 2 > s.len() { return Err(bad()) } let v = ((tag >> 2) as usize + 1, u16::from_le_bytes([s[i], s[i + 1]]) as usize); i += 2; v }
                    _ => { if i + 4 > s.len() { return Err(bad()) } let v = ((tag >> 2) as usize + 1, u32::from_le_bytes(s[i..i + 4].try_into().unwrap()) as usize); i += 4; v } };
                if off == 0 || off > o.len() { return Err(bad()) } let from = o.len() - off; for j in 0..len { let x = o[from + j]; o.push(x) } }
        }
    }
    if o.len() != n { return Err(bad()) } Ok(o)
}
pub fn snappy(s: &[u8]) -> Vec<u8> {
    let mut o = vec![]; let mut n = s.len() as u64; loop { if n < 128 { o.push(n as u8); break } o.push((n as u8 & 127) | 128); n >>= 7 }
    let lit = |o: &mut Vec<u8>, l: &[u8]| { for c in l.chunks(65536) { let n = c.len() - 1; if n < 60 { o.push((n as u8) << 2) } else if n < 256 { o.push(60 << 2); o.push(n as u8) } else { o.push(61 << 2); o.extend_from_slice(&(n as u16).to_le_bytes()) } o.extend_from_slice(c) } };
    let mut table = vec![0usize; 1 << 14]; let (mut i, mut start) = (0, 0);
    while i + 4 <= s.len() {
        let h = (u32::from_le_bytes(s[i..i + 4].try_into().unwrap()).wrapping_mul(0x1e35a7bd) >> 18) as usize; let c = table[h]; table[h] = i + 1;
        if c > 0 && i - (c - 1) < 65536 && s[c - 1..c + 3] == s[i..i + 4] {
            let from = c - 1; let mut len = 4; while i + len < s.len() && s[from + len] == s[i + len] && len < 64 { len += 1 }
            lit(&mut o, &s[start..i]); o.push(((len - 1) as u8) << 2 | 2); o.extend_from_slice(&((i - from) as u16).to_le_bytes()); i += len; start = i;
        } else { i += 1 }
    }
    lit(&mut o, &s[start..]); o
}
/// LZ4 blocks without a frame (LZ4_RAW), and the old form of Hadoop with a length in front of each block (LZ4).
fn unlz4(s: &[u8], size: usize) -> Result<Vec<u8>, String> {
    let bad = || "parquet: the LZ4 data is damaged".to_string(); let mut o = Vec::with_capacity(size); let mut i = 0;
    while i < s.len() {
        let t = s[i]; i += 1; let mut l = (t >> 4) as usize;
        if l == 15 { loop { let x = *s.get(i).ok_or_else(bad)?; i += 1; l += x as usize; if x != 255 { break } } }
        if i + l > s.len() { return Err(bad()) } o.extend_from_slice(&s[i..i + l]); i += l; if i >= s.len() { break }
        if i + 2 > s.len() { return Err(bad()) } let off = u16::from_le_bytes([s[i], s[i + 1]]) as usize; i += 2; let mut m = (t & 15) as usize;
        if m == 15 { loop { let x = *s.get(i).ok_or_else(bad)?; i += 1; m += x as usize; if x != 255 { break } } } m += 4;
        if off == 0 || off > o.len() { return Err(bad()) } let from = o.len() - off; for j in 0..m { let x = o[from + j]; o.push(x) }
    }
    Ok(o)
}
fn uncompress(codec: i64, s: &[u8], size: usize) -> Result<Vec<u8>, String> {
    match codec {
        0 => Ok(s.to_vec()), 1 => unsnappy(s),
        2 => { let mut o = Vec::with_capacity(size); flate2::read::MultiGzDecoder::new(s).take(1 << 31).read_to_end(&mut o).map_err(|_| "parquet: the gzip data is damaged")?; Ok(o) }
        6 => { let mut o = Vec::with_capacity(size); ruzstd::decoding::StreamingDecoder::new(s).map_err(|e| format!("parquet: Zstandard: {e}"))?.take(1 << 31).read_to_end(&mut o).map_err(|e| format!("parquet: Zstandard: {e}"))?; Ok(o) }
        7 => unlz4(s, size),
        5 => { // the Hadoop form: blocks with their sizes in front, big-endian
            let (mut o, mut i) = (Vec::with_capacity(size), 0); while i + 8 <= s.len() { let whole = u32::from_be_bytes(s[i..i + 4].try_into().unwrap()) as usize; i += 4; let mut got = 0;
                while got < whole && i + 4 <= s.len() { let c = u32::from_be_bytes(s[i..i + 4].try_into().unwrap()) as usize; i += 4; if i + c > s.len() { break } let b = unlz4(&s[i..i + c], whole)?; got += b.len(); o.extend(b); i += c } }
            if o.len() == size { Ok(o) } else { unlz4(s, size) } }
        4 => Err("parquet: Brotli is not read; write the file with snappy, gzip, lz4 or zstd".into()),
        _ => Err(format!("parquet: the compression {codec} is not known")),
    }
}

// ---- values
pub enum Vals { I(Vec<i64>), F(Vec<f64>), B(Vec<bool>), S(Vec<Vec<u8>>) }
impl Vals { fn len(&self) -> usize { match self { Vals::I(v) => v.len(), Vals::F(v) => v.len(), Vals::B(v) => v.len(), Vals::S(v) => v.len() } }
    fn pick(&self, ids: &[u32]) -> Result<Vals, String> { let n = self.len(); if ids.iter().any(|&i| i as usize >= n) { return Err("parquet: an index of the dictionary is outside it".into()) }
        Ok(match self { Vals::I(v) => Vals::I(ids.iter().map(|&i| v[i as usize]).collect()), Vals::F(v) => Vals::F(ids.iter().map(|&i| v[i as usize]).collect()), Vals::B(v) => Vals::B(ids.iter().map(|&i| v[i as usize]).collect()), Vals::S(v) => Vals::S(ids.iter().map(|&i| v[i as usize].clone()).collect()) }) }
    fn extend(&mut self, o: Vals) { match (self, o) { (Vals::I(a), Vals::I(b)) => a.extend(b), (Vals::F(a), Vals::F(b)) => a.extend(b), (Vals::B(a), Vals::B(b)) => a.extend(b), (Vals::S(a), Vals::S(b)) => a.extend(b), _ => {} } }
    fn empty(&self) -> Vals { match self { Vals::I(_) => Vals::I(vec![]), Vals::F(_) => Vals::F(vec![]), Vals::B(_) => Vals::B(vec![]), Vals::S(_) => Vals::S(vec![]) } }
}
/// The RLE and bit-packing hybrid of levels and dictionary indices; `n` values of `width` bits.
fn hybrid(s: &[u8], width: u32, n: usize) -> Result<Vec<u32>, String> {
    let bad = || "parquet: the levels or indices are damaged".to_string(); let mut o = Vec::with_capacity(n); let mut r = Rd { b: s, at: 0 }; let bytes = width.div_ceil(8) as usize;
    if width > 32 { return Err(bad()) }
    while o.len() < n {
        let h = r.var().map_err(|_| bad())?;
        if h & 1 == 0 { let count = (h >> 1) as usize; let b = r.take(bytes).map_err(|_| bad())?; let v = b.iter().rev().fold(0u32, |a, &x| a << 8 | x as u32); for _ in 0..count.min(n - o.len()) { o.push(v) } if count == 0 { return Err(bad()) } }
        else { let groups = (h >> 1) as usize; let b = r.take(groups * width as usize).map_err(|_| bad())?; let mask = if width == 32 { u32::MAX } else { (1u32 << width) - 1 };
            for k in 0..groups * 8 { if o.len() >= n { break } let bit = k * width as usize; let mut v = 0u64; for j in 0..(width as usize + 7) / 8 + 1 { if let Some(&x) = b.get(bit / 8 + j) { v |= (x as u64) << (8 * j) } } o.push(((v >> (bit % 8)) as u32) & mask) } }
    }
    Ok(o)
}
fn plain(t: i64, s: &[u8], n: usize, fixed: usize) -> Result<Vals, String> {
    let short = || "parquet: a page has fewer values than it says".to_string();
    Ok(match t {
        0 => { if s.len() * 8 < n { return Err(short()) } Vals::B((0..n).map(|i| s[i / 8] >> (i % 8) & 1 == 1).collect()) }
        1 => { if s.len() < n * 4 { return Err(short()) } Vals::I(s.chunks_exact(4).take(n).map(|c| i32::from_le_bytes(c.try_into().unwrap()) as i64).collect()) }
        2 => { if s.len() < n * 8 { return Err(short()) } Vals::I(s.chunks_exact(8).take(n).map(|c| i64::from_le_bytes(c.try_into().unwrap())).collect()) }
        3 => { if s.len() < n * 12 { return Err(short()) } Vals::I(s.chunks_exact(12).take(n).map(|c| { let ns = i64::from_le_bytes(c[..8].try_into().unwrap()); let day = u32::from_le_bytes(c[8..].try_into().unwrap()) as i64; (day - 2440588) * 86_400_000_000_000 + ns }).collect()) }
        4 => { if s.len() < n * 4 { return Err(short()) } Vals::F(s.chunks_exact(4).take(n).map(|c| f32::from_le_bytes(c.try_into().unwrap()) as f64).collect()) }
        5 => { if s.len() < n * 8 { return Err(short()) } Vals::F(s.chunks_exact(8).take(n).map(|c| f64::from_le_bytes(c.try_into().unwrap())).collect()) }
        6 => { let (mut v, mut i) = (Vec::with_capacity(n), 0); for _ in 0..n { if i + 4 > s.len() { return Err(short()) } let l = u32::from_le_bytes(s[i..i + 4].try_into().unwrap()) as usize; i += 4; if i + l > s.len() { return Err(short()) } v.push(s[i..i + l].to_vec()); i += l } Vals::S(v) }
        7 => { if fixed == 0 || s.len() < n * fixed { return Err(short()) } Vals::S(s.chunks_exact(fixed).take(n).map(|c| c.to_vec()).collect()) }
        _ => return Err(format!("parquet: the kind {t} is not known")),
    })
}
/// DELTA_BINARY_PACKED: whole numbers as differences, in blocks of mini blocks with their own widths. Gives the numbers and where it ended.
fn delta(s: &[u8], want: usize) -> Result<(Vec<i64>, usize), String> {
    let bad = || "parquet: the DELTA_BINARY_PACKED data is damaged".to_string(); let mut r = Rd { b: s, at: 0 };
    let block = r.var().map_err(|_| bad())? as usize; let minis = r.var().map_err(|_| bad())? as usize; let total = r.var().map_err(|_| bad())? as usize; let mut last = r.zig().map_err(|_| bad())?;
    if minis == 0 || block % minis != 0 || block == 0 || total > 1 << 31 { return Err(bad()) } let per = block / minis; let mut o = Vec::with_capacity(total.min(want.max(1) * 2)); if total > 0 { o.push(last) }
    while o.len() < total {
        let min = r.zig().map_err(|_| bad())?; let widths = r.take(minis).map_err(|_| bad())?.to_vec();
        for &w in &widths { if o.len() >= total { break } if w > 64 { return Err(bad()) } let b = r.take(per * w as usize / 8).map_err(|_| bad())?;
            for k in 0..per { if o.len() >= total { break } let bit = k * w as usize; let mut v: u128 = 0; for j in 0..(w as usize + 7) / 8 + 1 { if let Some(&x) = b.get(bit / 8 + j) { v |= (x as u128) << (8 * j) } }
                let d = if w == 0 { 0 } else { ((v >> (bit % 8)) as u64) & if w == 64 { u64::MAX } else { (1u64 << w) - 1 } }; last = last.wrapping_add(min).wrapping_add(d as i64); o.push(last) } }
    }
    Ok((o, r.at))
}
fn values(t: i64, enc: i64, s: &[u8], n: usize, fixed: usize, dict: &Option<Vals>) -> Result<Vals, String> {
    match enc {
        0 => plain(t, s, n, fixed),
        2 | 8 => { let d = dict.as_ref().ok_or("parquet: a page uses a dictionary that the column does not have")?; if n == 0 { return Ok(d.empty()) } let w = *s.first().ok_or("parquet: the indices are missing")? as u32; d.pick(&hybrid(&s[1..], w, n)?) }
        3 if t == 0 => { let l = u32::from_le_bytes(s.get(..4).ok_or("parquet: the booleans are missing")?.try_into().unwrap()) as usize; Ok(Vals::B(hybrid(&s[4..4 + l.min(s.len() - 4)], 1, n)?.into_iter().map(|v| v == 1).collect())) }
        5 => { let (v, _) = delta(s, n)?; Ok(Vals::I(v.into_iter().take(n).map(|x| if t == 1 { x as i32 as i64 } else { x }).collect())) }
        6 => { let (lens, at) = delta(s, n)?; let mut i = at; let mut v = Vec::with_capacity(n); for &l in lens.iter().take(n) { let l = l as usize; if i + l > s.len() { return Err("parquet: DELTA_LENGTH_BYTE_ARRAY is damaged".into()) } v.push(s[i..i + l].to_vec()); i += l } Ok(Vals::S(v)) }
        7 => { let (pre, a) = delta(s, n)?; let (suf, b) = delta(&s[a..], n)?; let mut i = a + b; let mut v: Vec<Vec<u8>> = Vec::with_capacity(n); let mut prev: Vec<u8> = vec![];
            for k in 0..n.min(pre.len()).min(suf.len()) { let (p, l) = (pre[k] as usize, suf[k] as usize); if p > prev.len() || i + l > s.len() { return Err("parquet: DELTA_BYTE_ARRAY is damaged".into()) } let mut x = prev[..p].to_vec(); x.extend_from_slice(&s[i..i + l]); i += l; prev = x.clone(); v.push(x) } Ok(Vals::S(v)) }
        9 => { let w = match t { 1 | 4 => 4, 2 | 5 => 8, 7 => fixed, _ => return Err("parquet: BYTE_STREAM_SPLIT on this kind".into()) }; if s.len() < n * w { return Err("parquet: BYTE_STREAM_SPLIT is damaged".into()) }
            let mut b = vec![0u8; n * w]; for k in 0..w { for i in 0..n { b[i * w + k] = s[k * n + i] } } plain(t, &b, n, fixed) }
        _ => Err(format!("parquet: the encoding {enc} is not known")),
    }
}

// ---- the file
pub struct Col { pub name: String, pub kind: &'static str, pub physical: i64, pub optional: bool, pub nested: bool, fixed: usize, pub path: Vec<String> }
pub struct File { meta: T, pub rows: i64, pub cols: Vec<Col> }
pub fn open(b: &[u8]) -> Result<File, String> {
    if b.len() < 12 || &b[..4] != b"PAR1" || &b[b.len() - 4..] != b"PAR1" { return Err(if b.len() >= 4 && &b[b.len() - 4..] == b"PARE" { "parquet: the file is encrypted".into() } else { "parquet: this is no Parquet file".into() }) }
    let n = u32::from_le_bytes(b[b.len() - 8..b.len() - 4].try_into().unwrap()) as usize; if n + 12 > b.len() { return Err("parquet: the metadata is damaged".into()) }
    let meta = Rd { b: &b[b.len() - 8 - n..b.len() - 8], at: 0 }.record(0)?; let schema = meta.list(2); let mut cols = vec![];
    // the leaves of the schema tree, depth first, each with its path and whether a list or record is on the way
    fn walk(s: &[T], i: &mut usize, path: &mut Vec<String>, repeated: bool, out: &mut Vec<Col>) {
        let Some(e) = s.get(*i) else { return }; *i += 1; let name = e.text(4).unwrap_or_default(); let kids = e.int(5).unwrap_or(0); let rep = e.int(3).unwrap_or(0);
        if kids > 0 { path.push(name); for _ in 0..kids { walk(s, i, path, repeated || rep == 2, out) } path.pop(); return }
        let t = e.int(1).unwrap_or(6); let logical = e.get(10); let conv = e.int(6);
        let text = t == 6 && (conv == Some(0) || logical.and_then(|l| l.get(1)).is_some() || logical.and_then(|l| l.get(4)).is_some() || logical.and_then(|l| l.get(12)).is_some()); // STRING, ENUM, JSON
        let kind = match t { 0 => "bool", 1 | 2 | 3 => "int", 4 | 5 => "float", 6 if text => "text", _ => "bytes" };
        let mut p = path[1..].to_vec(); p.push(name);
        out.push(Col { name: p.join("."), kind, physical: t, optional: rep == 1, nested: repeated || rep == 2 || p.len() > 1, fixed: e.int(2).unwrap_or(0) as usize, path: p })
    }
    let (mut i, mut path) = (1usize, vec![schema.first().and_then(|e| e.text(4)).unwrap_or_default()]); let top = schema.first().and_then(|e| e.int(5)).unwrap_or(0);
    for _ in 0..top { walk(schema, &mut i, &mut path, false, &mut cols) }
    let rows = meta.int(3).unwrap_or(0); Ok(File { meta, rows, cols })
}
/// The numbers of one column, and which rows have none.
pub fn column(b: &[u8], f: &File, which: usize) -> Result<(Vals, Vec<bool>), String> {
    let c = f.cols.get(which).ok_or("parquet: there is no such column")?;
    if c.nested { return Err(format!("parquet: the column `{}` holds lists or records, which are not read yet; read the other columns by name", c.name)) }
    let (mut out, mut missing): (Option<Vals>, Vec<bool>) = (None, vec![]);
    for rg in f.meta.list(4) {
        let cc = rg.list(1).get(which).ok_or("parquet: a row group has fewer columns")?; let m = cc.get(3).ok_or("parquet: a column has no metadata (it is in another file)")?;
        let codec = m.int(4).unwrap_or(0); let total = m.int(5).unwrap_or(0) as usize; let start = m.int(11).filter(|&x| x > 0).unwrap_or(m.int(9).unwrap_or(0)) as usize;
        let mut at = start; let mut seen = 0usize; let mut dict: Option<Vals> = None; let max_def = if c.optional { 1 } else { 0 };
        while seen < total {
            if at >= b.len() { return Err("parquet: a page is outside the file".into()) }
            let mut r = Rd { b: &b[at..], at: 0 }; let h = r.record(0)?; at += r.at; let size = h.int(3).unwrap_or(0) as usize; let full = h.int(2).unwrap_or(0) as usize;
            if at + size > b.len() { return Err("parquet: a page is outside the file".into()) } let page = &b[at..at + size]; at += size;
            match h.int(1).unwrap_or(0) {
                2 => { let d = h.get(7).ok_or("parquet: a dictionary page without its head")?; let data = uncompress(codec, page, full)?; dict = Some(plain(c.physical, &data, d.int(1).unwrap_or(0) as usize, c.fixed)?) }
                0 => { let d = h.get(5).ok_or("parquet: a data page without its head")?; let n = d.int(1).unwrap_or(0) as usize; let data = uncompress(codec, page, full)?; let mut s = &data[..];
                    let defs = if max_def > 0 { let l = u32::from_le_bytes(s.get(..4).ok_or("parquet: the levels are missing")?.try_into().unwrap()) as usize; if 4 + l > s.len() { return Err("parquet: the levels are damaged".into()) } let v = hybrid(&s[4..4 + l], 1, n)?; s = &s[4 + l..]; v } else { vec![1; n] };
                    let have = defs.iter().filter(|&&x| x == 1).count(); let v = values(c.physical, d.int(2).unwrap_or(0), s, have, c.fixed, &dict)?; put(&mut out, &mut missing, v, &defs)?; seen += n }
                3 => { let d = h.get(8).ok_or("parquet: a data page without its head")?; let n = d.int(1).unwrap_or(0) as usize; let dl = d.int(5).unwrap_or(0) as usize; let rl = d.int(6).unwrap_or(0) as usize;
                    if dl + rl > page.len() { return Err("parquet: the levels are damaged".into()) } let defs = if max_def > 0 { hybrid(&page[rl..rl + dl], 1, n)? } else { vec![1; n] };
                    let rest = &page[rl + dl..]; let data = if d.int(7).unwrap_or(1) == 1 { uncompress(codec, rest, full.saturating_sub(rl + dl))? } else { rest.to_vec() };
                    let have = defs.iter().filter(|&&x| x == 1).count(); let v = values(c.physical, d.int(4).unwrap_or(0), &data, have, c.fixed, &dict)?; put(&mut out, &mut missing, v, &defs)?; seen += n }
                _ => {}
            }
        }
    }
    let out = out.unwrap_or_else(|| match c.kind { "int" => Vals::I(vec![]), "float" => Vals::F(vec![]), "bool" => Vals::B(vec![]), _ => Vals::S(vec![]) }); Ok((out, missing))
}
fn put(out: &mut Option<Vals>, missing: &mut Vec<bool>, v: Vals, defs: &[u32]) -> Result<(), String> {
    // a missing value gets a zero or "" in its place, so every column is as long as the table
    let mut full = v.empty(); let mut k = 0;
    macro_rules! spread { ($src:expr, $dst:expr, $zero:expr) => {{ for &d in defs { if d == 1 { $dst.push($src.get(k).cloned().ok_or("parquet: a page has fewer values than levels")?); k += 1 } else { $dst.push($zero) } } }} }
    match (&v, &mut full) { (Vals::I(s), Vals::I(d)) => spread!(s, d, 0), (Vals::F(s), Vals::F(d)) => spread!(s, d, 0.0), (Vals::B(s), Vals::B(d)) => spread!(s, d, false), (Vals::S(s), Vals::S(d)) => spread!(s, d, vec![]), _ => {} }
    missing.extend(defs.iter().map(|&d| d == 0)); match out { Some(o) => o.extend(full), None => *out = Some(full) } Ok(())
}

/// One column to write: its name, its values, which are missing.
pub struct Out { pub name: String, pub vals: Vals, pub missing: Vec<bool>, pub text: bool }
pub fn write(cols: &[Out], codec: &str) -> Result<Vec<u8>, String> {
    let code = match codec { "none" | "" => 0, "snappy" => 1, "gzip" => 2, _ => return Err(format!("parquet: the compression `{codec}` is not written; none, snappy or gzip")) };
    let rows = cols.first().map_or(0, |c| c.vals.len()); for c in cols { if c.vals.len() != rows { return Err(format!("parquet: the column `{}` has {} rows, not {rows}", c.name, c.vals.len())) } if !c.missing.is_empty() && c.missing.len() != rows { return Err(format!("parquet: `missing` of `{}` is not as long as the column", c.name)) } }
    let mut o = b"PAR1".to_vec(); let mut chunks = vec![];
    for c in cols {
        let opt = c.missing.iter().any(|&m| m); let mut body = vec![];
        if opt { let mut lv = vec![]; let (mut i, n) = (0, rows); while i < n { let mut j = i; while j < n && c.missing[j] == c.missing[i] { j += 1 } let mut w = Wr::default(); w.var(((j - i) as u64) << 1); lv.extend(w.b); lv.push(!c.missing[i] as u8); i = j } body.extend((lv.len() as u32).to_le_bytes()); body.extend(lv) }
        let keep = |i: usize| !opt || !c.missing[i];
        match &c.vals { Vals::I(v) => for (i, x) in v.iter().enumerate() { if keep(i) { body.extend(x.to_le_bytes()) } }, Vals::F(v) => for (i, x) in v.iter().enumerate() { if keep(i) { body.extend(x.to_le_bytes()) } },
            Vals::S(v) => for (i, x) in v.iter().enumerate() { if keep(i) { body.extend((x.len() as u32).to_le_bytes()); body.extend(x) } },
            Vals::B(v) => { let k: Vec<bool> = v.iter().enumerate().filter(|(i, _)| keep(*i)).map(|(_, &b)| b).collect(); let mut bits = vec![0u8; k.len().div_ceil(8)]; for (i, &b) in k.iter().enumerate() { if b { bits[i / 8] |= 1 << (i % 8) } } body.extend(bits) } }
        let packed = match code { 0 => body.clone(), 1 => snappy(&body), _ => { let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); e.write_all(&body).map_err(|e| e.to_string())?; e.finish().map_err(|e| e.to_string())? } };
        let mut h = Wr::default(); h.last.push(0); h.i32(1, 0); h.i32(2, body.len() as i64); h.i32(3, packed.len() as i64); h.begin(5); h.i32(1, rows as i64); h.i32(2, 0); h.i32(3, 3); h.i32(4, 3); h.end(); h.b.push(0);
        let at = o.len(); o.extend(&h.b); o.extend(&packed); chunks.push((at, h.b.len() + body.len(), h.b.len() + packed.len(), opt));
    }
    let phys = |v: &Vals| match v { Vals::B(_) => 0, Vals::I(_) => 2, Vals::F(_) => 5, Vals::S(_) => 6 };
    let mut m = Wr::default(); m.last.push(0); m.i32(1, 1); m.list(2, 12, cols.len() + 1);
    m.item(); m.bin(4, b"schema"); m.i32(5, cols.len() as i64); m.end();
    for (c, k) in cols.iter().zip(&chunks) { m.item(); m.i32(1, phys(&c.vals)); m.i32(3, k.3 as i64); m.bin(4, c.name.as_bytes()); if c.text { m.i32(6, 0); m.begin(10); m.begin(1); m.end(); m.end() } m.end() }
    m.i64(3, rows as i64); m.list(4, 12, 1); m.item(); m.list(1, 12, cols.len());
    for (c, k) in cols.iter().zip(&chunks) { m.item(); m.i64(2, k.0 as i64); m.begin(3); m.i32(1, phys(&c.vals)); m.list(2, 5, 2); m.zig(0); m.zig(3); m.list(3, 8, 1); m.var(c.name.len() as u64); m.b.extend(c.name.as_bytes()); m.i32(4, code); m.i64(5, rows as i64); m.i64(6, k.1 as i64); m.i64(7, k.2 as i64); m.i64(9, k.0 as i64); m.end(); m.end() }
    m.i64(2, chunks.iter().map(|k| k.1 as i64).sum()); m.i64(3, rows as i64); m.end(); m.bin(6, b"zurvan"); m.b.push(0);
    o.extend(&m.b); o.extend((m.b.len() as u32).to_le_bytes()); o.extend(b"PAR1"); Ok(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parts() {
        let t = b"the same words, the same words, the same words again and again and again".repeat(20);
        assert_eq!(unsnappy(&snappy(&t)).unwrap(), t); assert!(snappy(&t).len() < t.len() / 4); assert_eq!(unsnappy(&snappy(b"")).unwrap(), b"");
        assert_eq!(hybrid(&[0x06, 0x05, 0x03, 0x88, 0xC6, 0xFA], 3, 11).unwrap(), vec![5, 5, 5, 0, 1, 2, 3, 4, 5, 6, 7]);
        let cols = [Out { name: "n".into(), vals: Vals::I(vec![1, -2, 3]), missing: vec![false, true, false], text: false }, Out { name: "s".into(), vals: Vals::S(vec![b"a".to_vec(), b"".to_vec(), "سلام".as_bytes().to_vec()]), missing: vec![], text: true }];
        for codec in ["none", "snappy", "gzip"] { let f = write(&cols, codec).unwrap(); let o = open(&f).unwrap(); assert_eq!(o.rows, 3); let (v, m) = column(&f, &o, 0).unwrap(); assert!(matches!(v, Vals::I(ref x) if x == &vec![1, 0, 3])); assert_eq!(m, vec![false, true, false]);
            let (s, _) = column(&f, &o, 1).unwrap(); assert!(matches!(s, Vals::S(ref x) if x[2] == "سلام".as_bytes())); assert_eq!(o.cols[1].kind, "text") }
    }
}
