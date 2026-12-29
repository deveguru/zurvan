//! The ciphers of block chains, from well-known crates (k256, ring, sha3, ripemd). What is built from them stands in `lib/chain.zur`.
use crate::{native::{give, raw_bytes}, rt::*}; use k256::{ecdsa::{RecoveryId, Signature, SigningKey, VerifyingKey}, elliptic_curve::ff::PrimeField};
use ring::signature::KeyPair;
fn b(v: u64) -> &'static [u8] { raw(fields(v)[0]) }
fn key(k: &[u8]) -> Result<SigningKey, String> { SigningKey::from_slice(k).map_err(|_| "this is no private key: it has 32 bytes and a number that the curve allows".into()) }
fn point(k: &VerifyingKey, short: bool) -> Vec<u8> { k.to_sec1_point(short).as_bytes().to_vec() }
fn sign(k: &[u8], hash: &[u8]) -> Result<Vec<u8>, String> { if hash.len() != 32 { return Err("a hash of 32 bytes is signed".into()) } let (s, r) = key(k)?.sign_prehash_recoverable(hash); let mut o = s.to_bytes().to_vec(); o.push(r.to_byte()); Ok(o) }
fn recover(hash: &[u8], sig: &[u8]) -> Result<Vec<u8>, String> { let bad = |_| "the signature is wrong".to_string(); if hash.len() != 32 || sig.len() != 65 { return Err("a hash of 32 bytes and a signature of 65 are needed".into()) } let s = Signature::from_slice(&sig[..64]).map_err(bad)?; let r = RecoveryId::from_byte(sig[64]).ok_or("the signature is wrong")?; Ok(point(&VerifyingKey::recover_from_prehash(hash, &s, r).map_err(bad)?, false)) }
/// The next private key of a tree of keys: both numbers added on the curve's own circle.
fn add(k: &[u8], t: &[u8]) -> Result<Vec<u8>, String> { let n = |x: &[u8]| -> Option<k256::Scalar> { Option::from(k256::Scalar::from_repr(<[u8; 32]>::try_from(x).ok()?.into())) }; let s = n(k).zip(n(t)).map(|(a, b)| a + b).filter(|s| *s != k256::Scalar::ZERO).ok_or("these numbers give no private key")?; Ok(s.to_repr().to_vec()) }
fn ed(seed: &[u8]) -> Result<ring::signature::Ed25519KeyPair, String> { ring::signature::Ed25519KeyPair::from_seed_unchecked(seed).map_err(|_| "this is no private key: it has 32 bytes".into()) }
fn out(c: &mut Ctx, r: Result<Vec<u8>, String>) -> u64 { c.res(r, |c, v| (give(c, v), true)) }
pub const TABLE: &[(&str, F)] = &[
    ("keccak_", |c, a| { use sha3::Digest; give(c, sha3::Keccak256::digest(raw_bytes(a[0])).to_vec()) }),
    ("ripemd_", |c, a| { use ripemd::Digest; give(c, ripemd::Ripemd160::digest(raw_bytes(a[0])).to_vec()) }),
    ("hmac512_", |c, a| { let k = ring::hmac::Key::new(ring::hmac::HMAC_SHA512, b(a[0])); give(c, ring::hmac::sign(&k, b(a[1])).as_ref().to_vec()) }),
    ("stretch512_", |c, a| { let mut o = vec![0; 64]; let n = std::num::NonZeroU32::new((a[2] as i64).clamp(1, 10_000_000) as u32).unwrap(); ring::pbkdf2::derive(ring::pbkdf2::PBKDF2_HMAC_SHA512, n, b(a[1]), b(a[0]), &mut o); give(c, o) }),
    ("secp_public_", |c, a| { let r = key(b(a[0])).map(|k| point(k.verifying_key(), a[1] != 0)); out(c, r) }),
    ("secp_sign_", |c, a| { let r = sign(b(a[0]), b(a[1])); out(c, r) }), ("secp_recover_", |c, a| { let r = recover(b(a[0]), b(a[1])); out(c, r) }), ("secp_add_", |c, a| { let r = add(b(a[0]), b(a[1])); out(c, r) }),
    ("ed_public_", |c, a| { let r = ed(b(a[0])).map(|k| k.public_key().as_ref().to_vec()); out(c, r) }), ("ed_sign_", |c, a| { let r = ed(b(a[0])).map(|k| k.sign(b(a[1])).as_ref().to_vec()); out(c, r) }),
    ("ed_ok_", |_, a| ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, b(a[0])).verify(b(a[1]), b(a[2])).is_ok() as u64),
    ("words_bip39_", |c, _| c.str(include_str!("words/bip39-english.txt"))),
];
