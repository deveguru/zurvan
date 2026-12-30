//! The graphics card of NVIDIA through its own driver (nvcuda.dll, libcuda.so.1), without the CUDA toolkit: the driver compiles
//! the PTX below for the card it has. Matrices are multiplied in tiles of 16×16 that are kept in the shared memory of the card,
//! in 32 bits. A machine without such a card or driver says so; nothing else changes.
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};

const PTX: &str = r#".version 6.0
.target sm_50
.address_size 64
.visible .entry mm(.param .u64 pa, .param .u64 pb, .param .u64 pc, .param .u32 pn, .param .u32 pk, .param .u32 pm, .param .u64 psa, .param .u64 psb)
{
    .reg .pred %p<10>;
    .reg .b32 %r<32>;
    .reg .f32 %f<8>;
    .reg .b64 %rd<20>;
    .shared .align 4 .f32 ta[256];
    .shared .align 4 .f32 tb[256];
    ld.param.u64 %rd1, [pa];
    ld.param.u64 %rd2, [pb];
    ld.param.u64 %rd3, [pc];
    ld.param.u32 %r1, [pn];
    ld.param.u32 %r2, [pk];
    ld.param.u32 %r3, [pm];
    ld.param.u64 %rd4, [psa];
    ld.param.u64 %rd5, [psb];
    cvta.to.global.u64 %rd1, %rd1;
    cvta.to.global.u64 %rd2, %rd2;
    cvta.to.global.u64 %rd3, %rd3;
    mov.u32 %r4, %tid.x;
    mov.u32 %r5, %tid.y;
    mov.u32 %r6, %ctaid.x;
    mov.u32 %r7, %ctaid.y;
    mov.u32 %r8, %ctaid.z;
    shl.b32 %r9, %r7, 4;
    add.u32 %r9, %r9, %r5;
    shl.b32 %r10, %r6, 4;
    add.u32 %r10, %r10, %r4;
    cvt.u64.u32 %rd6, %r8;
    mul.lo.u64 %rd7, %rd6, %rd4;
    shl.b64 %rd7, %rd7, 2;
    add.u64 %rd1, %rd1, %rd7;
    mul.lo.u64 %rd8, %rd6, %rd5;
    shl.b64 %rd8, %rd8, 2;
    add.u64 %rd2, %rd2, %rd8;
    mul.wide.u32 %rd9, %r1, %r3;
    mul.lo.u64 %rd9, %rd9, %rd6;
    shl.b64 %rd9, %rd9, 2;
    add.u64 %rd3, %rd3, %rd9;
    mov.f32 %f1, 0f00000000;
    shl.b32 %r11, %r5, 4;
    add.u32 %r11, %r11, %r4;
    shl.b32 %r11, %r11, 2;
    mov.u32 %r12, ta;
    add.u32 %r13, %r12, %r11;
    mov.u32 %r14, tb;
    add.u32 %r15, %r14, %r11;
    mov.u32 %r16, 0;
TILE:
    setp.ge.u32 %p1, %r16, %r2;
    @%p1 bra DONE;
    add.u32 %r17, %r16, %r4;
    setp.lt.u32 %p2, %r9, %r1;
    setp.lt.u32 %p3, %r17, %r2;
    and.pred %p4, %p2, %p3;
    mov.f32 %f2, 0f00000000;
    mul.lo.u32 %r18, %r9, %r2;
    add.u32 %r18, %r18, %r17;
    mul.wide.u32 %rd10, %r18, 4;
    add.u64 %rd11, %rd1, %rd10;
    @%p4 ld.global.f32 %f2, [%rd11];
    st.shared.f32 [%r13], %f2;
    add.u32 %r19, %r16, %r5;
    setp.lt.u32 %p5, %r19, %r2;
    setp.lt.u32 %p6, %r10, %r3;
    and.pred %p7, %p5, %p6;
    mov.f32 %f3, 0f00000000;
    mul.lo.u32 %r20, %r19, %r3;
    add.u32 %r20, %r20, %r10;
    mul.wide.u32 %rd12, %r20, 4;
    add.u64 %rd13, %rd2, %rd12;
    @%p7 ld.global.f32 %f3, [%rd13];
    st.shared.f32 [%r15], %f3;
    bar.sync 0;
    shl.b32 %r21, %r5, 6;
    add.u32 %r21, %r12, %r21;
    shl.b32 %r22, %r4, 2;
    add.u32 %r22, %r14, %r22;
    mov.u32 %r23, 0;
STEP:
    ld.shared.f32 %f4, [%r21];
    ld.shared.f32 %f5, [%r22];
    fma.rn.f32 %f1, %f4, %f5, %f1;
    add.u32 %r21, %r21, 4;
    add.u32 %r22, %r22, 64;
    add.u32 %r23, %r23, 1;
    setp.lt.u32 %p8, %r23, 16;
    @%p8 bra STEP;
    bar.sync 0;
    add.u32 %r16, %r16, 16;
    bra TILE;
DONE:
    setp.lt.u32 %p2, %r9, %r1;
    setp.lt.u32 %p3, %r10, %r3;
    and.pred %p9, %p2, %p3;
    @!%p9 bra END;
    mul.lo.u32 %r24, %r9, %r3;
    add.u32 %r24, %r24, %r10;
    mul.wide.u32 %rd14, %r24, 4;
    add.u64 %rd15, %rd3, %rd14;
    st.global.f32 [%rd15], %f1;
END:
    ret;
}
"#;

type R = i32;
struct Fns {
    init: unsafe extern "system" fn(u32) -> R,
    count: unsafe extern "system" fn(*mut i32) -> R,
    device: unsafe extern "system" fn(*mut i32, i32) -> R,
    name: unsafe extern "system" fn(*mut u8, i32, i32) -> R,
    total: unsafe extern "system" fn(*mut usize, i32) -> R,
    retain: unsafe extern "system" fn(*mut usize, i32) -> R,
    current: unsafe extern "system" fn(usize) -> R,
    load: unsafe extern "system" fn(*mut usize, *const c_void) -> R,
    function: unsafe extern "system" fn(*mut usize, usize, *const u8) -> R,
    alloc: unsafe extern "system" fn(*mut u64, usize) -> R,
    free: unsafe extern "system" fn(u64) -> R,
    up: unsafe extern "system" fn(u64, *const c_void, usize) -> R,
    down: unsafe extern "system" fn(*mut c_void, u64, usize) -> R,
    launch: unsafe extern "system" fn(usize, u32, u32, u32, u32, u32, u32, u32, usize, *mut *mut c_void, *mut *mut c_void) -> R,
    sync: unsafe extern "system" fn() -> R,
    error: unsafe extern "system" fn(R, *mut *const u8) -> R,
}
pub struct Card { f: Fns, ctx: usize, mm: usize, pub name: String, pub memory: usize }
unsafe impl Send for Card {}
unsafe impl Sync for Card {}

#[cfg(windows)] unsafe extern "system" { fn LoadLibraryA(n: *const u8) -> *mut c_void; fn GetProcAddress(h: *mut c_void, n: *const u8) -> *mut c_void; }
#[cfg(all(unix, not(target_os = "macos")))] unsafe extern "C" { fn dlopen(n: *const u8, f: i32) -> *mut c_void; fn dlsym(h: *mut c_void, n: *const u8) -> *mut c_void; }
fn library() -> Option<*mut c_void> {
    #[cfg(windows)] { let h = unsafe { LoadLibraryA(c"nvcuda.dll".as_ptr() as *const u8) }; return (!h.is_null()).then_some(h) }
    #[cfg(all(unix, not(target_os = "macos")))] { for n in [c"libcuda.so.1", c"libcuda.so"] { let h = unsafe { dlopen(n.as_ptr() as *const u8, 2) }; if !h.is_null() { return Some(h) } } return None }
    #[allow(unreachable_code)] None
}
fn symbol(h: *mut c_void, name: &str) -> Result<*mut c_void, String> {
    let n = format!("{name}\0");
    #[cfg(windows)] let p = unsafe { GetProcAddress(h, n.as_ptr()) };
    #[cfg(all(unix, not(target_os = "macos")))] let p = unsafe { dlsym(h, n.as_ptr()) };
    #[cfg(not(any(windows, all(unix, not(target_os = "macos")))))] let p: *mut c_void = { let _ = (h, &n); std::ptr::null_mut() };
    if p.is_null() { Err(format!("the driver of the card has no {name}")) } else { Ok(p) }
}
impl Card {
    fn check(&self, r: R, what: &str) -> Result<(), String> {
        if r == 0 { return Ok(()) }
        let mut s: *const u8 = std::ptr::null(); unsafe { (self.f.error)(r, &mut s) };
        let m = if s.is_null() { format!("error {r}") } else { unsafe { std::ffi::CStr::from_ptr(s as *const std::ffi::c_char) }.to_string_lossy().into_owned() };
        Err(format!("the graphics card: {what}: {m}"))
    }
    fn open() -> Result<Card, String> {
        let h = library().ok_or("there is no NVIDIA card here, or no driver for it")?;
        macro_rules! get { ($n:literal) => { unsafe { std::mem::transmute::<*mut c_void, _>(symbol(h, $n)?) } } }
        let f = Fns { init: get!("cuInit"), count: get!("cuDeviceGetCount"), device: get!("cuDeviceGet"), name: get!("cuDeviceGetName"), total: get!("cuDeviceTotalMem_v2"),
            retain: get!("cuDevicePrimaryCtxRetain"), current: get!("cuCtxSetCurrent"), load: get!("cuModuleLoadData"), function: get!("cuModuleGetFunction"),
            alloc: get!("cuMemAlloc_v2"), free: get!("cuMemFree_v2"), up: get!("cuMemcpyHtoD_v2"), down: get!("cuMemcpyDtoH_v2"), launch: get!("cuLaunchKernel"),
            sync: get!("cuCtxSynchronize"), error: get!("cuGetErrorString") };
        let mut c = Card { f, ctx: 0, mm: 0, name: String::new(), memory: 0 };
        c.check(unsafe { (c.f.init)(0) }, "start")?;
        let mut n = 0; c.check(unsafe { (c.f.count)(&mut n) }, "count")?; if n < 1 { return Err("the driver sees no card".into()) }
        let mut d = 0; c.check(unsafe { (c.f.device)(&mut d, 0) }, "the first card")?;
        let mut name = [0u8; 256]; c.check(unsafe { (c.f.name)(name.as_mut_ptr(), 255, d) }, "name")?; c.name = String::from_utf8_lossy(&name[..name.iter().position(|&x| x == 0).unwrap_or(0)]).into_owned();
        let mut mem = 0; c.check(unsafe { (c.f.total)(&mut mem, d) }, "memory")?; c.memory = mem;
        let mut ctx = 0; c.check(unsafe { (c.f.retain)(&mut ctx, d) }, "context")?; c.ctx = ctx; c.check(unsafe { (c.f.current)(c.ctx) }, "context")?;
        let ptx = format!("{PTX}\0"); let mut m = 0; c.check(unsafe { (c.f.load)(&mut m, ptx.as_ptr() as *const c_void) }, "the PTX")?;
        let mut mm = 0; c.check(unsafe { (c.f.function)(&mut mm, m, c"mm".as_ptr() as *const u8) }, "the kernel")?; c.mm = mm;
        Ok(c)
    }
}
static CARD: OnceLock<Result<Card, String>> = OnceLock::new();
static ONE: Mutex<()> = Mutex::new(());
pub fn card() -> Result<&'static Card, String> { CARD.get_or_init(Card::open).as_ref().map_err(|e| e.clone()) }

/// Room on the card that is given back however the work ends.
struct Room<'a> { c: &'a Card, p: Vec<u64> }
impl Room<'_> { fn take(&mut self, n: usize) -> Result<u64, String> { let mut d = 0u64; self.c.check(unsafe { (self.c.f.alloc)(&mut d, n.max(4)) }, "memory")?; self.p.push(d); Ok(d) } }
impl Drop for Room<'_> { fn drop(&mut self) { for &d in &self.p { unsafe { (self.c.f.free)(d) }; } } }

/// As `tensor::matmul`, on the card, in 32 bits.
pub fn matmul(a: &[f64], b: &[f64], batch: usize, n: usize, k: usize, m: usize, sa: usize, sb: usize) -> Result<Vec<f64>, String> {
    let c = card()?; let _one = ONE.lock().unwrap_or_else(|e| e.into_inner()); c.check(unsafe { (c.f.current)(c.ctx) }, "context")?;
    if n == 0 || m == 0 || batch == 0 { return Ok(vec![0.0; batch * n * m]) }
    if [n, k, m].iter().any(|&x| x > u32::MAX as usize / 2) || batch > 65535 { return Err("the graphics card: the matrices are too large for one call".into()) }
    let fa: Vec<f32> = a.iter().map(|&x| x as f32).collect(); let fb: Vec<f32> = b.iter().map(|&x| x as f32).collect(); let mut out = vec![0f32; batch * n * m];
    let mut room = Room { c, p: vec![] };
    let (da, db, dc) = (room.take(fa.len() * 4)?, room.take(fb.len() * 4)?, room.take(out.len() * 4)?);
    c.check(unsafe { (c.f.up)(da, fa.as_ptr() as *const c_void, fa.len() * 4) }, "copy")?;
    c.check(unsafe { (c.f.up)(db, fb.as_ptr() as *const c_void, fb.len() * 4) }, "copy")?;
    let (mut pa, mut pb, mut pc, mut pn, mut pk, mut pm, mut psa, mut psb) = (da, db, dc, n as u32, k as u32, m as u32, sa as u64, sb as u64);
    let mut args: [*mut c_void; 8] = [&mut pa as *mut _ as _, &mut pb as *mut _ as _, &mut pc as *mut _ as _, &mut pn as *mut _ as _, &mut pk as *mut _ as _, &mut pm as *mut _ as _, &mut psa as *mut _ as _, &mut psb as *mut _ as _];
    c.check(unsafe { (c.f.launch)(c.mm, m.div_ceil(16) as u32, n.div_ceil(16) as u32, batch as u32, 16, 16, 1, 0, 0, args.as_mut_ptr(), std::ptr::null_mut()) }, "start of the kernel")?;
    c.check(unsafe { (c.f.sync)() }, "the kernel")?;
    c.check(unsafe { (c.f.down)(out.as_mut_ptr() as *mut c_void, dc, out.len() * 4) }, "copy back")?;
    Ok(out.into_iter().map(|x| x as f64).collect())
}
