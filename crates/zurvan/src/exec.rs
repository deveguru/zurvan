//! Memory that holds machine code: written first, then only readable and executable, never both.
#[cfg(windows)] mod sys {
    unsafe extern "system" { fn VirtualAlloc(at: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8; fn VirtualProtect(at: *mut u8, size: usize, protect: u32, old: *mut u32) -> i32; fn VirtualFree(at: *mut u8, size: usize, kind: u32) -> i32; }
    pub unsafe fn get(n: usize) -> *mut u8 { unsafe { VirtualAlloc(std::ptr::null_mut(), n, 0x3000, 4) } }
    pub unsafe fn lock(p: *mut u8, n: usize) -> bool { let mut old = 0; unsafe { VirtualProtect(p, n, 0x20, &mut old) != 0 } }
    pub unsafe fn give(p: *mut u8, _: usize) { unsafe { VirtualFree(p, 0, 0x8000); } }
}
#[cfg(unix)] mod sys {
    pub unsafe fn get(n: usize) -> *mut u8 { let p = unsafe { libc::mmap(std::ptr::null_mut(), n, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS, -1, 0) }; if p == libc::MAP_FAILED { std::ptr::null_mut() } else { p as *mut u8 } }
    pub unsafe fn lock(p: *mut u8, n: usize) -> bool { unsafe { libc::mprotect(p as _, n, libc::PROT_READ | libc::PROT_EXEC) == 0 } }
    pub unsafe fn give(p: *mut u8, n: usize) { unsafe { libc::munmap(p as _, n); } }
}
use crate::{rt::*, stacks::Stack, x64::*};
pub struct Exec { p: *mut u8, n: usize, ways: Vec<*const ()>, /** where every function starts */ pub table: Vec<*const u8> }
unsafe impl Send for Exec {} unsafe impl Sync for Exec {}
impl Exec {
    /// `None` when this processor cannot run the code or the system does not allow it; then the reference engine does the work.
    pub fn new(c: &Code) -> Option<Exec> {
        #[cfg(target_arch = "x86_64")] if !std::arch::is_x86_feature_detected!("sse4.1") { return None } if !cfg!(target_arch = "x86_64") { return None }
        let n = c.bytes.len().max(1); let p = unsafe { sys::get(n) }; if p.is_null() { return None } let e = Exec { p, n, ways: c.ways.iter().map(|w| unsafe { p.add(*w as usize) as *const () }).collect(), table: c.at.iter().map(|a| if *a == NONE { std::ptr::null() } else { unsafe { p.add(*a as usize) as *const u8 } }).collect() };
        unsafe { std::ptr::copy_nonoverlapping(c.bytes.as_ptr(), p, c.bytes.len()); if !sys::lock(p, n) { return None } } Some(e)
    }
}
impl Drop for Exec { fn drop(&mut self) { unsafe { sys::give(self.p, self.n) } } }
/// Calls a function of the program from outside.
pub fn call(c: &mut Ctx, f: u32, a: &[u64]) -> u64 {
    let l = unsafe { &*(c.engine as *const crate::run::Loaded) }; let x = l.code.as_ref().expect("machine code"); let mut b = [0u64; 7]; for (i, v) in a.iter().enumerate() { if i < 7 { b[i] = *v } else { c.more[i - 7] = *v } }
    #[cfg(target_arch = "x86_64")] { let go: extern "sysv64" fn(*mut Ctx, *const u8, *const u64) -> u64 = unsafe { std::mem::transmute(x.ways[W_ENTER]) }; let r = go(c, x.table[f as usize], b.as_ptr()); if c.trap != 0 { 0 } else { r } }
    #[cfg(not(target_arch = "x86_64"))] { let _ = (f, x.p, &x.ways, b); unreachable!() }
}
impl Exec {
    /// Gives a task the ways to everything built in.
    pub fn equip(&self, c: &mut Ctx) { c.table = self.table.as_ptr(); c.help.copy_from_slice(&self.ways[W_HELP..W_HELP + HELPS]) }
}
fn code(c: &Ctx) -> &'static Exec { unsafe { (*(c.engine as *const crate::run::Loaded)).code.as_ref().expect("machine code") } }
/// Makes it a light task on a small stack, which waits for its first call.
pub fn small(c: &mut Ctx, s: &Stack) {
    c.native = 1; c.stack = s as *const Stack as *const (); c.deepest(s.limit()); c.sp = s.top() - 64; unsafe { let p = c.sp as *mut u64; for i in 0..5 { *p.add(i) = 0 } *p.add(5) = code(c).ways[W_START] as u64 }
}
/// What it calls next.
pub fn aim(c: &mut Ctx, f: u32, a: &[u64]) { c.entry = code(c).table[f as usize]; for (i, v) in a.iter().enumerate() { if i < 7 { c.go[i] = *v } else { c.more[i - 7] = *v } } }
/// Runs it until it leaves its stack; `parked` says why.
pub fn resume(c: &mut Ctx) { #[cfg(target_arch = "x86_64")] { let go: extern "sysv64" fn(*mut Ctx) = unsafe { std::mem::transmute(code(c).ways[W_RESUME]) }; go(c) } #[cfg(not(target_arch = "x86_64"))] { let _ = c; unreachable!() } }
