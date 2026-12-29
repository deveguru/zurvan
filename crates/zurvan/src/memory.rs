//! Where the memory of a program comes from.
/// Linux gives memory in pieces of 2 MB when it can. For a small program that is mostly waste (6 of 10 MB), so it is switched
/// off at the start, and on again with the first large block, where it makes long lists faster.
pub struct Alloc; const LARGE: usize = 4 << 20;
#[cfg(target_os = "linux")] pub fn pieces(large: bool) { static ON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); use std::sync::atomic::Ordering::Relaxed; if large && (ON.load(Relaxed) || ON.swap(true, Relaxed)) { return } unsafe { libc::prctl(libc::PR_SET_THP_DISABLE, !large as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong, 0 as libc::c_ulong); } }
#[cfg(not(target_os = "linux"))] #[inline(always)] pub fn pieces(_: bool) {}
unsafe impl std::alloc::GlobalAlloc for Alloc {
    #[inline] unsafe fn alloc(&self, l: std::alloc::Layout) -> *mut u8 { if l.size() > LARGE { pieces(true) } unsafe { mimalloc::MiMalloc.alloc(l) } }
    #[inline] unsafe fn alloc_zeroed(&self, l: std::alloc::Layout) -> *mut u8 { if l.size() > LARGE { pieces(true) } unsafe { mimalloc::MiMalloc.alloc_zeroed(l) } }
    #[inline] unsafe fn realloc(&self, p: *mut u8, l: std::alloc::Layout, n: usize) -> *mut u8 { if n > LARGE { pieces(true) } unsafe { mimalloc::MiMalloc.realloc(p, l, n) } }
    #[inline] unsafe fn dealloc(&self, p: *mut u8, l: std::alloc::Layout) { unsafe { mimalloc::MiMalloc.dealloc(p, l) } }
}
