//! What the machine around a program gives: time and chance. In a browser both come from the page.
#[cfg(not(target_arch = "wasm32"))] mod sys {
    pub fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }
    pub fn random(b: &mut [u8]) -> bool { getrandom::fill(b).is_ok() }
}
#[cfg(target_arch = "wasm32")] mod sys {
    pub fn now_ms() -> u64 { unsafe { crate::web::js_now() as u64 } }
    pub fn random(b: &mut [u8]) -> bool { unsafe { crate::web::js_random(b.as_mut_ptr(), b.len()) } true }
}
pub use sys::*;
pub fn number() -> u64 { let mut b = [0; 8]; random(&mut b); u64::from_le_bytes(b) }
