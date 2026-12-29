//! Linux on x86-64, called directly.
use core::{alloc::{GlobalAlloc, Layout}, arch::{asm, global_asm}, cell::UnsafeCell, ptr::null_mut};
/// Deep programs need a deep stack; the memory is only taken where it is used.
const STACK: usize = 256 << 20;
fn call(n: usize, a: [usize; 6]) -> isize { let r; unsafe { asm!("syscall", inlateout("rax") n => r, in("rdi") a[0], in("rsi") a[1], in("rdx") a[2], in("r10") a[3], in("r8") a[4], in("r9") a[5], lateout("rcx") _, lateout("r11") _, options(nostack)) } r }
pub fn exit(code: i32) -> ! { loop { call(231, [code as usize, 0, 0, 0, 0, 0]); } }
pub fn write(to: usize, mut b: &[u8]) -> bool { while !b.is_empty() { let n = call(1, [to, b.as_ptr() as usize, b.len(), 0, 0, 0]); if n == -4 { continue } if n <= 0 { return false } b = &b[n as usize..] } true }
pub fn is_terminal() -> bool { let mut t = [0u8; 64]; call(16, [1, 0x5401, t.as_mut_ptr() as usize, 0, 0, 0]) == 0 }
pub fn now_ms() -> u64 { let mut t = [0i64; 2]; call(228, [0, t.as_mut_ptr() as usize, 0, 0, 0, 0]); (t[0] * 1000 + t[1] / 1_000_000) as u64 }
pub fn random(b: &mut [u64]) { call(318, [b.as_mut_ptr() as usize, b.len() * 8, 0, 0, 0, 0]); }
fn map(size: usize, flags: usize) -> *mut u8 { let r = call(9, [0, size, 3, 0x22 | flags, usize::MAX, 0]); if r < 0 && r > -4096 { null_mut() } else { r as *mut u8 } }
/// The processor has the wide registers, and Linux keeps them when it changes between programs.
pub fn avx() -> u8 { use core::arch::x86_64::*; let c = __cpuid(1).ecx; if c >> 27 & 3 != 3 { return 0 } let a: u32; unsafe { asm!("xgetbv", in("ecx") 0, out("eax") a, out("edx") _, options(nomem, nostack)) } (a & 6 == 6) as u8 }
static FLOOR: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn stack_floor() -> u64 { FLOOR.load(core::sync::atomic::Ordering::Relaxed) }
// the stack that Linux gives is 8 MB; the program runs on its own
global_asm!(".globl _start", "_start:", "xor ebp, ebp", "mov rbx, rsp", "and rsp, -16", "call {f}", "mov rsp, rax", "mov rdi, rbx", "call {g}", "ud2", f = sym new_stack, g = sym crate::start);
extern "C" fn new_stack() -> usize { let mut n = STACK; loop { let p = map(n, 0x4000 | 0x20000); if !p.is_null() { FLOOR.store(p as u64 + (n as u64 / 8).min(1 << 20), core::sync::atomic::Ordering::Relaxed); return p as usize + n } n /= 4; if n < 1 << 16 { write(2, b"error: no memory for a stack\n"); exit(2) } } }
#[panic_handler] fn panic(i: &core::panic::PanicInfo) -> ! { struct E; impl core::fmt::Write for E { fn write_str(&mut self, s: &str) -> core::fmt::Result { write(2, s.as_bytes()); Ok(()) } } let _ = core::fmt::write(&mut E, format_args!("internal error: {}\n", i.message())); exit(134) }

/// One thread, so nothing has to be locked. Up to 32 KB: blocks in powers of two, given back to a list of their size. Larger
/// ones come from Linux alone and go back to it; Linux can make them grow without copying.
/// `kept`: a few pieces of the size that the heap asks for again and again (`pages.rs`); asking Linux each time is slow.
struct Memory { free: UnsafeCell<[*mut u8; 16]>, at: UnsafeCell<(usize, usize)>, kept: UnsafeCell<([usize; 4], usize)> }
const AGAIN: usize = 512 << 10;
unsafe impl Sync for Memory {}
#[global_allocator] static MEMORY: Memory = Memory { free: UnsafeCell::new([null_mut(); 16]), at: UnsafeCell::new((0, 0)), kept: UnsafeCell::new(([0; 4], 0)) };
const SMALL: usize = 32 << 10; const PIECE: usize = 256 << 10;
fn class(l: &Layout) -> Option<u32> { let n = l.size().max(l.align()).max(16); if n <= SMALL { Some(n.next_power_of_two().trailing_zeros()) } else { None } }
fn pages(n: usize) -> usize { (n + 4095) & !4095 }
unsafe impl GlobalAlloc for Memory {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 { unsafe {
        let Some(k) = class(&l) else {
            if l.size() == AGAIN && l.align() == 8192 { let (k, n) = &mut *self.kept.get(); if *n > 0 { *n -= 1; return k[*n] as *mut u8 } }
            if l.align() <= 4096 { return map(pages(l.size()), 0) } // more than asked, and what is too much goes back at once
            let n = pages(l.size()); let p = map(n + l.align(), 0) as usize; if p == 0 { return null_mut() } let a = (p + l.align() - 1) & !(l.align() - 1); if a > p { call(11, [p, a - p, 0, 0, 0, 0]); } let end = p + n + l.align(); if end > a + n { call(11, [a + n, end - a - n, 0, 0, 0, 0]); } return a as *mut u8
        };
        let f = &mut (*self.free.get())[k as usize]; if !f.is_null() { let p = *f; *f = *(p as *mut *mut u8); return p }
        let n = 1usize << k; let (at, end) = &mut *self.at.get(); let a = (*at + n - 1) & !(n - 1); if *at != 0 && a + n <= *end { *at = a + n; return a as *mut u8 }
        let p = map(PIECE, 0) as usize; if p == 0 { return null_mut() } *end = p + PIECE; let a = (p + n - 1) & !(n - 1); *at = a + n; a as *mut u8
    } }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { match class(&l) { Some(k) => { let f = &mut (*self.free.get())[k as usize]; *(p as *mut *mut u8) = *f; *f = p } None => { if l.size() == AGAIN && l.align() == 8192 { let (k, n) = &mut *self.kept.get(); if *n < 4 { k[*n] = p as usize; *n += 1; return } } call(11, [p as usize, pages(l.size()), 0, 0, 0, 0]); } } } }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 { unsafe {
        let new = Layout::from_size_align_unchecked(n, l.align()); let (a, b) = (class(&l), class(&new)); if a.is_some() && a == b { return p }
        if a.is_none() && b.is_none() && l.align() <= 4096 { let r = call(25, [p as usize, pages(l.size()), pages(n), 1, 0, 0]); return if r < 0 && r > -4096 { null_mut() } else { r as *mut u8 } }
        let q = self.alloc(new); if !q.is_null() { core::ptr::copy_nonoverlapping(p, q, l.size().min(n)); self.dealloc(p, l) } q
    } }
}

// What the compiler itself expects to be there. The loops are assembly, because otherwise it would turn them into calls of themselves.
#[unsafe(no_mangle)] extern "C" fn rust_eh_personality() {}
#[unsafe(no_mangle)] extern "C" fn _Unwind_Resume() -> ! { exit(134) }
macro_rules! ends { ($d:ident $s:ident $n:ident $($t:ty)*) => { $(const { assert!(size_of::<$t>() <= 16) }; if $n >= size_of::<$t>() { let k = $n - size_of::<$t>(); let (a, b) = (($s as *const $t).read_unaligned(), ($s.add(k) as *const $t).read_unaligned()); ($d as *mut $t).write_unaligned(a); ($d.add(k) as *mut $t).write_unaligned(b); return $d })* } }
use core::arch::x86_64::__m128i;
#[unsafe(no_mangle)] unsafe extern "C" fn memcpy(d: *mut u8, s: *const u8, n: usize) -> *mut u8 { unsafe {
    if n <= 32 { ends!(d s n __m128i u64 u32 u16 u8); return d }
    if n >= 1024 { asm!("rep movsb", inout("rcx") n => _, inout("rdi") d => _, inout("rsi") s => _, options(nostack, preserves_flags)); return d }
    let k = n - 16; let last = (s.add(k) as *const __m128i).read_unaligned(); asm!("2:", "movups {x}, [{s} + {i}]", "movups [{d} + {i}], {x}", "add {i}, 16", "cmp {i}, {k}", "jb 2b", x = out(xmm_reg) _, s = in(reg) s, d = in(reg) d, i = inout(reg) 0usize => _, k = in(reg) k, options(nostack)); (d.add(k) as *mut __m128i).write_unaligned(last); d
} }
#[unsafe(no_mangle)] unsafe extern "C" fn memmove(d: *mut u8, s: *const u8, n: usize) -> *mut u8 { unsafe {
    if n <= 32 { ends!(d s n __m128i u64 u32 u16 u8); return d } if (d as usize).wrapping_sub(s as usize) >= n { return if (s as usize).wrapping_sub(d as usize) >= n { memcpy(d, s, n) } else { asm!("rep movsb", inout("rcx") n => _, inout("rdi") d => _, inout("rsi") s => _, options(nostack, preserves_flags)); d } }
    // from the end: eight at a time, the rest at the front one by one
    asm!("2:", "cmp {n}, 8", "jb 3f", "sub {n}, 8", "mov {x}, [{s} + {n}]", "mov [{d} + {n}], {x}", "jmp 2b", "3:", "test {n}, {n}", "jz 4f", "dec {n}", "mov {x:l}, [{s} + {n}]", "mov [{d} + {n}], {x:l}", "jmp 3b", "4:", n = inout(reg) n => _, x = out(reg_abcd) _, s = in(reg) s, d = in(reg) d, options(nostack)); d
} }
#[unsafe(no_mangle)] unsafe extern "C" fn memset(d: *mut u8, v: i32, n: usize) -> *mut u8 { unsafe { asm!("rep stosb", inout("rcx") n => _, inout("rdi") d => _, in("al") v as u8, options(nostack, preserves_flags)); d } }
#[unsafe(no_mangle)] unsafe extern "C" fn memcmp(a: *const u8, b: *const u8, n: usize) -> i32 { unsafe {
    let mut i = 0; while i + 8 <= n { let (x, y) = ((a.add(i) as *const u64).read_unaligned(), (b.add(i) as *const u64).read_unaligned()); if x != y { return if x.swap_bytes() < y.swap_bytes() { -1 } else { 1 } } i += 8 }
    while i < n { let (x, y) = (a.add(i).read_volatile(), b.add(i).read_volatile()); if x != y { return x as i32 - y as i32 } i += 1 } 0
} }
#[unsafe(no_mangle)] unsafe extern "C" fn bcmp(a: *const u8, b: *const u8, n: usize) -> i32 { unsafe { memcmp(a, b, n) } }
#[unsafe(no_mangle)] unsafe extern "C" fn strlen(s: *const u8) -> usize { let mut n = 0; while unsafe { s.add(n).read_volatile() } != 0 { n += 1 } n }
