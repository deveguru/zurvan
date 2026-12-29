//! `zurvan hardware`: looks at the computer and decides, by rules that everybody can read, how much of it a program should use
//! and what is worth installing. Nothing is sent anywhere. Every decision comes with its reason.
use serde_json::{Value as J, json};
#[derive(Clone, Debug, Default)]
pub struct Seen { pub arch: String, pub system: String, pub processor: String, pub cores: u64, pub features: Vec<String>, /** MB, the smaller one of the computer and of the limit it runs under */ pub memory: u64, pub free: u64, pub disk: u64, pub graphics: Vec<String>, /** MB */ pub graphics_memory: u64, pub kind: String, pub battery: bool }
#[derive(Clone, Debug)]
pub struct Plan { pub size: &'static str, pub cores: u64, pub threads: u64, /** MB that one site may use */ pub memory: u64, pub model: &'static str, pub parts: Vec<(&'static str, bool, String)>, pub why: Vec<String> }

#[cfg(target_os = "linux")] fn read(p: &str) -> String { std::fs::read_to_string(p).unwrap_or_default().trim().to_string() }
pub fn look() -> Seen {
    let mut s = Seen { arch: std::env::consts::ARCH.into(), system: std::env::consts::OS.into(), cores: std::thread::available_parallelism().map_or(1, |n| n.get() as u64), kind: "computer".into(), ..Default::default() };
    #[cfg(target_arch = "x86_64")] { macro_rules! has { ($($f:tt),*) => { $(if std::arch::is_x86_feature_detected!($f) { s.features.push($f.into()) })* } } has!("sse4.1", "avx", "avx2", "fma", "avx512f", "aes"); }
    #[cfg(target_arch = "aarch64")] { macro_rules! has { ($($f:tt),*) => { $(if std::arch::is_aarch64_feature_detected!($f) { s.features.push($f.into()) })* } } has!("neon", "aes", "dotprod"); }
    #[cfg(target_os = "linux")] {
        let m = read("/proc/meminfo"); let kb = |k: &str| m.lines().find(|l| l.starts_with(k)).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok()).unwrap_or(0) / 1024; s.memory = kb("MemTotal:"); s.free = kb("MemAvailable:");
        // a container or a service may have less than the computer
        let own = read("/proc/self/cgroup").lines().find_map(|l| l.strip_prefix("0::").map(String::from)).unwrap_or_default(); let mut at = format!("/sys/fs/cgroup{own}"); loop { if let Ok(n) = read(&format!("{at}/memory.max")).parse::<u64>() { s.memory = s.memory.min(n >> 20); s.free = s.free.min(n >> 20) } let Some(i) = at.rfind('/').filter(|i| *i >= "/sys/fs/cgroup".len()) else { break }; at.truncate(i) }
        let c = read("/proc/cpuinfo"); s.processor = c.lines().find(|l| l.starts_with("model name") || l.starts_with("Model")).and_then(|l| l.split_once(':')).map(|x| x.1.trim().into()).unwrap_or_default();
        if c.contains("hypervisor") { s.kind = "virtual machine".into() } if std::path::Path::new("/.dockerenv").exists() || std::path::Path::new("/run/.containerenv").exists() { s.kind = "container".into() } if read("/proc/device-tree/model").contains("Raspberry") { s.kind = "Raspberry Pi".into() }
        s.battery = std::fs::read_dir("/sys/class/power_supply").is_ok_and(|d| d.flatten().any(|e| read(&e.path().join("type").to_string_lossy()) == "Battery"));
        for e in std::fs::read_dir("/sys/class/drm").into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); if !n.starts_with("card") || n.contains('-') { continue } let v = read(&e.path().join("device/vendor").to_string_lossy()); let maker = match v.as_str() { "0x10de" => "NVIDIA", "0x1002" => "AMD", "0x8086" => "Intel", "0x15ad" | "0x1234" | "0x1af4" => continue, _ => "other" }; s.graphics.push(maker.into()); if let Ok(b) = read(&e.path().join("device/mem_info_vram_total").to_string_lossy()).parse::<u64>() { s.graphics_memory = s.graphics_memory.max(b >> 20) } }
        let mut v: libc::statvfs = unsafe { std::mem::zeroed() }; if unsafe { libc::statvfs(c"/".as_ptr(), &mut v) } == 0 { s.disk = (v.f_bavail as u64 * v.f_frsize as u64) >> 20 }
    }
    #[cfg(windows)] {
        #[repr(C)] #[derive(Default)] struct Mem { size: u32, load: u32, n: [u64; 7] } unsafe extern "system" { fn GlobalMemoryStatusEx(m: *mut Mem) -> i32; fn GetDiskFreeSpaceExW(d: *const u16, free: *mut u64, all: *mut u64, total: *mut u64) -> i32; }
        let mut m = Mem { size: std::mem::size_of::<Mem>() as u32, ..Default::default() }; if unsafe { GlobalMemoryStatusEx(&mut m) } != 0 { s.memory = m.n[0] >> 20; s.free = m.n[1] >> 20 } let (mut f, mut a, mut b) = (0, 0, 0); if unsafe { GetDiskFreeSpaceExW(std::ptr::null(), &mut f, &mut a, &mut b) } != 0 { s.disk = f >> 20 } s.processor = std::env::var("PROCESSOR_IDENTIFIER").unwrap_or_default();
    }
    // the driver of NVIDIA tells the memory only through its own tool
    if let Some(o) = std::process::Command::new("nvidia-smi").args(["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"]).output().ok().filter(|o| o.status.success()) { for l in String::from_utf8_lossy(&o.stdout).lines() { if let Some((n, m)) = l.rsplit_once(',') { s.graphics.retain(|g| g != "NVIDIA"); s.graphics.push(n.trim().into()); s.graphics_memory = s.graphics_memory.max(m.trim().parse().unwrap_or(0)) } } }
    s
}
/// The rules. The same computer always gets the same answer.
pub fn plan(s: &Seen) -> Plan {
    let mut why = vec![]; let size = match s.memory { 0..=700 => "tiny", 701..=2500 => "small", 2501..=12000 => "middle", _ => "large" }; why.push(format!("{} MB of memory: {size}", s.memory));
    let cores = if size == "tiny" { 1 } else { s.cores.clamp(1, 256) }; if cores < s.cores { why.push(format!("only 1 of {} cores, because every worker needs memory of its own", s.cores)) }
    let threads = match size { "tiny" => 8, "small" => 32, "middle" => 128, _ => 512 }; let memory = match size { "tiny" => s.memory * 60 / 100, "small" => s.memory / 2, _ => (s.memory / 3).min(16_000) }.max(64);
    let vector = s.features.iter().any(|f| f == "avx2" || f == "neon"); let model = if s.graphics_memory >= 10_000 { "a model of 7 to 14 billion on the graphics card" } else if s.graphics_memory >= 5_500 { "a model of 4 to 8 billion on the graphics card" } else if s.memory >= 14_000 && s.cores >= 6 && vector { "a small model of up to 4 billion on the processor, slowly" } else { "none here; a model over the network" };
    why.push(match () { _ if s.graphics_memory > 0 => format!("{} MB on the graphics card decide about local models", s.graphics_memory), _ if !vector => "no local model: the processor has no AVX2 or NEON".into(), _ if model.starts_with("none") => "no local model: that needs 14 GB of memory and 6 cores, or a graphics card with 6 GB".into(), _ => "the memory is enough for a small local model".into() });
    let native = s.arch == "x86_64" && s.features.iter().any(|f| f == "sse4.1"); if !native { why.push(format!("no machine code for {} yet: programs run on the reference engine, many times slower", s.arch)) }
    let need = |ok: bool, t: String| (ok, t); let mut parts = vec![]; let mut add = |n: &'static str, (ok, t): (bool, String)| parts.push((n, ok, t));
    add("sites with SQLite", need(s.memory >= 128 && s.disk >= 300, "128 MB of memory and 300 MB of disk".into())); add("daily backups", need(s.disk >= 2_000, "2 GB of free disk".into())); add("pictures and video", need(s.memory >= 1_500 && s.cores >= 2, "1.5 GB and 2 cores".into())); add("search by meaning", need(s.memory >= 6_000 && vector, "6 GB and AVX2 or NEON".into())); add("a desktop", need(s.memory >= 2_000 && !s.graphics.is_empty(), "2 GB and a graphics card".into()));
    Plan { size, cores, threads, memory, model, parts, why }
}
pub fn json(s: &Seen, p: &Plan) -> J { json!({"seen": {"arch": s.arch, "system": s.system, "kind": s.kind, "processor": s.processor, "cores": s.cores, "features": s.features, "memory_mb": s.memory, "free_mb": s.free, "disk_mb": s.disk, "graphics": s.graphics, "graphics_mb": s.graphics_memory, "battery": s.battery}, "plan": {"size": p.size, "cores": p.cores, "threads": p.threads, "memory_mb": p.memory, "local_model": p.model, "parts": p.parts.iter().map(|(n, ok, t)| json!({"name": n, "fits": ok, "needs": t})).collect::<Vec<_>>(), "why": p.why}}) }
pub fn show(s: &Seen, p: &Plan) -> String {
    let gb = |m: u64| if m >= 1024 { format!("{:.1} GB", m as f64 / 1024.0) } else { format!("{m} MB") };
    format!("What is here\n  {} {}, {}\n  {} cores {}{}\n  memory {}, {} free; disk {} free\n  graphics: {}\n\nWhat Zurvan does with it: {}\n  a site gets {} core(s) and at most {}\n  local model: {}\n{}\n\nWhy\n{}", s.system, s.arch, s.kind, s.cores, s.processor, if s.features.is_empty() { String::new() } else { format!(" ({})", s.features.join(" ")) }, gb(s.memory), gb(s.free), gb(s.disk), if s.graphics.is_empty() { "none of its own".into() } else { s.graphics.join(", ") }, p.size, p.cores, gb(p.memory), p.model, p.parts.iter().map(|(n, ok, t)| format!("  {} {n}{}", if *ok { "yes" } else { "no " }, if *ok { String::new() } else { format!(" (needs {t})") })).collect::<Vec<_>>().join("\n"), p.why.iter().map(|w| format!("  {w}")).collect::<Vec<_>>().join("\n"))
}
#[cfg(test)] mod tests {
    use super::*;
    fn s(memory: u64, cores: u64, gpu: u64, f: &[&str]) -> Seen { Seen { arch: "x86_64".into(), memory, cores, graphics_memory: gpu, disk: 20_000, features: f.iter().map(|x| x.to_string()).collect(), ..Default::default() } }
    #[test] fn small_and_large() {
        let p = plan(&s(512, 4, 0, &["sse4.1"])); assert_eq!((p.size, p.cores, p.memory), ("tiny", 1, 307)); assert!(p.model.starts_with("none"));
        let p = plan(&s(32_000, 16, 0, &["sse4.1", "avx2"])); assert_eq!((p.size, p.cores), ("large", 16)); assert!(p.model.contains("processor")); assert!(plan(&s(16_000, 8, 12_000, &["avx2"])).model.contains("7 to 14"));
        assert!(plan(&Seen { arch: "aarch64".into(), memory: 900, ..Default::default() }).why.iter().any(|w| w.contains("reference engine"))); assert!(plan(&s(0, 1, 0, &[])).memory >= 64); let x = look(); assert!(x.memory > 0 && x.cores > 0 && x.disk > 0, "{x:?}");
    }
}
