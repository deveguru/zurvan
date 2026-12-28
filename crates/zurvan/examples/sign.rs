//! Release keys. `sign new FILE` makes a key and prints its public half; `sign with FILE MANIFEST` writes MANIFEST.sig
use ring::{rand::SystemRandom, signature::{Ed25519KeyPair, KeyPair}};
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Vec<u8> { (0..s.trim().len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect() }
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.iter().map(|s| s.as_str()).collect::<Vec<_>>()[..] {
        ["new", f] => { assert!(!std::path::Path::new(f).exists(), "{f} exists; a key is never overwritten"); let k = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap(); std::fs::write(f, hex(k.as_ref())).unwrap(); println!("{}", hex(Ed25519KeyPair::from_pkcs8(k.as_ref()).unwrap().public_key().as_ref())) }
        ["with", f, m] => { let k = Ed25519KeyPair::from_pkcs8(&unhex(&std::fs::read_to_string(f).unwrap())).unwrap(); std::fs::write(format!("{m}.sig"), hex(k.sign(&std::fs::read(m).unwrap()).as_ref()) + "\n").unwrap() }
        _ => { eprintln!("sign new FILE | sign with FILE MANIFEST"); std::process::exit(2) }
    }
}
