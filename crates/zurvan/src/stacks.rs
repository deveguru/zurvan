//! Stacks of light tasks. Each has a megabyte of addresses; memory is only used where the task really goes. On Linux the
//! system gives it page by page, on Windows a task asks for more when a function is called near the end (`more`).
use std::sync::Mutex;
const SLOTS: usize = 64; const WARM: usize = 256;
#[cfg(windows)] const FIRST: usize = 8 << 10;
/// Left free below the limit: for functions that call nothing, and for the way to the big stack.
pub const SPARE: u64 = 4 << 10;
struct Free { size: usize, list: Vec<usize> }
static FREE: Mutex<Free> = Mutex::new(Free { size: 1 << 20, list: vec![] });
pub struct Stack { at: usize, size: usize, #[cfg(windows)] low: std::cell::Cell<usize> }
unsafe impl Send for Stack {}
#[cfg(windows)] unsafe extern "system" { fn VirtualAlloc(at: *mut u8, size: usize, kind: u32, protect: u32) -> *mut u8; fn VirtualFree(at: *mut u8, size: usize, kind: u32) -> i32; }
#[cfg(windows)] fn slab(size: usize) -> usize { unsafe { VirtualAlloc(std::ptr::null_mut(), size, 0x2000, 1) as usize } }
#[cfg(windows)] fn commit(at: usize, size: usize) -> bool { unsafe { !VirtualAlloc(at as *mut u8, size, 0x1000, 4).is_null() } }
#[cfg(unix)] fn slab(size: usize) -> usize { let p = unsafe { libc::mmap(std::ptr::null_mut(), size, libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANONYMOUS | libc::MAP_NORESERVE, -1, 0) }; if p == libc::MAP_FAILED { return 0 }
    // else Linux may back the first touch of a stack with 2 MB at once
    #[cfg(target_os = "linux")] unsafe { libc::madvise(p, size, libc::MADV_NOHUGEPAGE); } p as usize }
impl Stack {
    pub fn new() -> Option<Stack> {
        let (at, size) = { let mut g = FREE.lock().unwrap(); loop { if let Some(a) = g.list.pop() { break (a, g.size) } let s = slab(g.size * SLOTS); if s != 0 { let z = g.size; g.list.extend((0..SLOTS).rev().map(|i| s + i * z)); continue } /* hosts that limit addresses: smaller stacks */ if g.size > 64 << 10 && !cfg!(windows) { g.size /= 4 } else { return None } } };
        #[cfg(windows)] { if !commit(at + size - FIRST, FIRST) { FREE.lock().unwrap().list.push(at); return None } Some(Stack { at, size, low: (at + size - FIRST).into() }) }
        #[cfg(unix)] Some(Stack { at, size })
    }
    pub fn top(&self) -> u64 { (self.at + self.size) as u64 }
    #[cfg(windows)] pub fn limit(&self) -> u64 { self.low.get() as u64 + SPARE }
    #[cfg(unix)] pub fn limit(&self) -> u64 { self.at as u64 + SPARE }
    /// Twice as much; false when all of it is in use.
    #[cfg(windows)] pub fn more(&self) -> bool { let have = self.at + self.size - self.low.get(); let want = (have * 2).min(self.size); if want == have || !commit(self.low.get() - (want - have), want - have) { return false } self.low.set(self.at + self.size - want); true }
    #[cfg(unix)] pub fn more(&self) -> bool { false }
}
impl Drop for Stack {
    fn drop(&mut self) {
        let mut g = FREE.lock().unwrap(); let many = g.list.len() > WARM; if g.size == self.size { g.list.push(self.at) } let _ = many;
        #[cfg(windows)] { let keep = if many { 0 } else { FIRST }; let from = self.low.get(); let to = self.at + self.size - keep; if from < to { unsafe { VirtualFree(from as *mut u8, to - from, 0x4000); } } }
        #[cfg(unix)] if many { unsafe { libc::madvise(self.at as *mut _, self.size, libc::MADV_DONTNEED); } }
    }
}
