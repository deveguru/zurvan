//! The model file of SentencePiece (`tokenizer.model` of Llama 2, Mistral, T5, Gemma, ALBERT, XLM-R ...) and its normaliser:
//! the rules of `precompiled_charsmap` live in a Darts double-array trie, and the text is changed by the longest rule at each
//! place, as normalizer.cc does it. The pieces and the models are in lib/corpus.zur (`SentencePiece`).

fn var(b: &[u8], at: &mut usize) -> Result<u64, String> { let (mut v, mut s) = (0u64, 0); loop { let x = *b.get(*at).ok_or("sentencepiece: the model file is damaged")?; *at += 1; if s < 64 { v |= ((x & 127) as u64) << s } if x & 128 == 0 { return Ok(v) } s += 7; if s > 70 { return Err("sentencepiece: the model file is damaged".into()) } } }
/// The fields of one message: number, and either a whole number, 4 or 8 bytes, or a run of bytes.
fn fields(b: &[u8]) -> Result<Vec<(u64, u64, &[u8])>, String> {
    let (mut at, mut out) = (0, vec![]);
    while at < b.len() {
        let h = var(b, &mut at)?; let (n, t) = (h >> 3, h & 7);
        match t { 0 => { let v = var(b, &mut at)?; out.push((n, v, &b[0..0])) }
            1 => { if at + 8 > b.len() { return Err("sentencepiece: the model file is damaged".into()) } out.push((n, u64::from_le_bytes(b[at..at + 8].try_into().unwrap()), &b[0..0])); at += 8 }
            5 => { if at + 4 > b.len() { return Err("sentencepiece: the model file is damaged".into()) } out.push((n, u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as u64, &b[0..0])); at += 4 }
            2 => { let l = var(b, &mut at)? as usize; if at + l > b.len() { return Err("sentencepiece: the model file is damaged".into()) } out.push((n, l as u64, &b[at..at + l])); at += l }
            _ => return Err("sentencepiece: this is no model of SentencePiece".into()) }
    }
    Ok(out)
}
/// The model as JSON: its pieces with scores and kinds (1 normal, 2 unknown, 3 control, 4 user defined, 5 unused, 6 byte),
/// the kind of model (1 Unigram, 2 BPE, 3 words, 4 letters), and how the text is prepared.
pub fn model(b: &[u8]) -> Result<String, String> {
    let (mut pieces, mut kind, mut bytes, mut suffix, mut digits) = (vec![], 1u64, false, false, false);
    let (mut prefix, mut extra, mut escape, mut map, mut name) = (true, true, true, Vec::new(), String::new());
    for (n, v, d) in fields(b)? {
        match n {
            1 => { let (mut p, mut s, mut t) = (String::new(), 0f32, 1u64); for (m, v, d) in fields(d)? { match m { 1 => p = String::from_utf8_lossy(d).into_owned(), 2 => s = f32::from_bits(v as u32), 3 => t = v, _ => {} } } pieces.push(serde_json::json!([p, s as f64, t])) }
            2 => for (m, v, _) in fields(d)? { match m { 3 => kind = v, 35 => bytes = v != 0, 24 => suffix = v != 0, 25 => digits = v != 0, _ => {} } },
            3 => for (m, v, d) in fields(d)? { match m { 1 => name = String::from_utf8_lossy(d).into_owned(), 2 => map = d.to_vec(), 3 => prefix = v != 0, 4 => extra = v != 0, 5 => escape = v != 0, _ => {} } },
            _ => { let _ = (v, d); }
        }
    }
    if pieces.is_empty() { return Err("sentencepiece: the model has no pieces".into()) }
    use base64::Engine as _;
    Ok(serde_json::json!({"pieces": pieces, "kind": kind, "byte_fallback": bytes, "suffix": suffix, "split_digits": digits, "prefix": prefix, "extra": extra, "escape": escape, "rules": base64::engine::general_purpose::STANDARD.encode(&map), "name": name}).to_string())
}
/// The longest rule of the trie that starts the text: how many bytes it takes and what it gives.
fn rule<'a>(units: &[u32], out: &'a [u8], s: &[u8]) -> Option<(usize, &'a [u8])> {
    if units.is_empty() { return None }
    let off = |u: u32| ((u >> 10) << ((u & (1 << 9)) >> 6)) as usize; let mut pos = off(units[0]); let mut best = None;
    for (i, &c) in s.iter().enumerate() {
        pos ^= c as usize; let u = *units.get(pos)?; if (u & ((1 << 31) | 0xff)) != c as u32 { break }
        pos ^= off(u); if (u >> 8) & 1 == 1 { let v = (units.get(pos)? & ((1 << 31) - 1)) as usize; if v < out.len() { let end = out[v..].iter().position(|&x| x == 0).map_or(out.len(), |e| v + e); best = Some((i + 1, &out[v..end])) } }
    }
    best
}
/// The text as the model sees it: the rules, spaces as ▁, the extra spaces away, and ▁ in front.
pub fn normalize(rules: &[u8], users: &[&str], text: &str, prefix: bool, extra: bool, escape: bool, suffix: bool) -> String {
    let (units, out): (Vec<u32>, &[u8]) = if rules.len() >= 4 { let n = (u32::from_le_bytes(rules[..4].try_into().unwrap()) as usize).min(rules.len() - 4); (rules[4..4 + n].chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect(), &rules[4 + n..]) } else { (vec![], &[]) };
    let step = |s: &[u8]| -> (Vec<u8>, usize) {
        if let Some(u) = users.iter().filter(|u| !u.is_empty() && s.starts_with(u.as_bytes())).max_by_key(|u| u.len()) { return (u.as_bytes().to_vec(), u.len()) }
        if let Some((n, to)) = rule(&units, out, s) { return (to.to_vec(), n) }
        let n = match s[0] { x if x < 0x80 => 1, x if x >> 5 == 6 => 2, x if x >> 4 == 14 => 3, x if x >> 3 == 30 => 4, _ => 0 };
        if n == 0 || n > s.len() || std::str::from_utf8(&s[..n]).is_err() { return ("\u{fffd}".as_bytes().to_vec(), 1) } (s[..n].to_vec(), n)
    };
    let (mut s, mut o) = (text.as_bytes(), Vec::with_capacity(text.len() + 3)); let space: &[u8] = if escape { "▁".as_bytes() } else { b" " };
    if extra { while !s.is_empty() { let (p, n) = step(s); if p != b" " { break } s = &s[n..] } }
    if s.is_empty() { return String::new() }
    if !suffix && prefix { o.extend_from_slice(space) }
    let mut prev = extra;
    while !s.is_empty() {
        let (p, n) = step(s); let mut sp = &p[..]; while prev && sp.first() == Some(&b' ') { sp = &sp[1..] }
        if !sp.is_empty() { for &c in sp { if escape && c == b' ' { o.extend_from_slice("▁".as_bytes()) } else { o.push(c) } } prev = sp.last() == Some(&b' ') }
        s = &s[n..]; prev = prev && extra;
    }
    if extra { while o.ends_with(space) { o.truncate(o.len() - space.len()) } }
    if suffix && prefix { o.extend_from_slice(space) }
    String::from_utf8_lossy(&o).into_owned()
}
