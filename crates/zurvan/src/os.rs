//! The service `Os`: what the first program of a system needs. Only on Linux and only with the rights of the administrator.
use crate::rt::*;
#[cfg(target_os = "linux")] mod sys {
    use std::{ffi::CString, io, os::fd::AsRawFd};
    fn c(s: &str) -> io::Result<CString> { CString::new(s).map_err(|_| io::ErrorKind::InvalidInput.into()) }
    fn ok(r: i64) -> io::Result<()> { if r < 0 { Err(io::Error::last_os_error()) } else { Ok(()) } }
    pub fn mount(what: &str, at: &str, kind: &str) -> io::Result<()> { std::fs::create_dir_all(at)?; let (w, a, k) = (c(what)?, c(at)?, c(kind)?); ok(unsafe { libc::mount(w.as_ptr(), a.as_ptr(), k.as_ptr(), 0, std::ptr::null()) } as i64) }
    pub fn load(file: &str) -> io::Result<()> { let f = std::fs::File::open(file)?; let none = c("")?; let r = unsafe { libc::syscall(libc::SYS_finit_module, f.as_raw_fd(), none.as_ptr(), 0) }; if r < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::EEXIST) { return Ok(()) } ok(r) }
    fn addr(ip: std::net::Ipv4Addr) -> libc::sockaddr { let a = libc::sockaddr_in { sin_family: libc::AF_INET as _, sin_port: 0, sin_addr: libc::in_addr { s_addr: u32::from(ip).to_be() }, sin_zero: [0; 8] }; unsafe { std::mem::transmute(a) } }
    /// Gives a network card its address and switches it on; an empty gateway means none.
    pub fn network(card: &str, ip: &str, bits: i64, gateway: &str) -> io::Result<()> {
        let bad = |_| io::Error::new(io::ErrorKind::InvalidInput, "not an IPv4 address"); let ip = ip.parse().map_err(bad)?; if card.is_empty() || card.len() >= libc::IFNAMSIZ || !(1..=32).contains(&bits) { return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad card name or network size")) }
        let s = std::net::UdpSocket::bind("0.0.0.0:0")?; let fd = s.as_raw_fd(); let mut r: libc::ifreq = unsafe { std::mem::zeroed() }; for (d, b) in r.ifr_name.iter_mut().zip(card.bytes()) { *d = b as _ }
        unsafe {
            r.ifr_ifru.ifru_addr = addr(ip); ok(libc::ioctl(fd, libc::SIOCSIFADDR as _, &r) as i64)?; r.ifr_ifru.ifru_netmask = addr(std::net::Ipv4Addr::from(u32::MAX << (32 - bits))); ok(libc::ioctl(fd, libc::SIOCSIFNETMASK as _, &r) as i64)?;
            ok(libc::ioctl(fd, libc::SIOCGIFFLAGS as _, &mut r) as i64)?; r.ifr_ifru.ifru_flags |= (libc::IFF_UP | libc::IFF_RUNNING) as i16; ok(libc::ioctl(fd, libc::SIOCSIFFLAGS as _, &r) as i64)?;
            if !gateway.is_empty() { let mut t: libc::rtentry = std::mem::zeroed(); t.rt_dst = addr(std::net::Ipv4Addr::UNSPECIFIED); t.rt_genmask = addr(std::net::Ipv4Addr::UNSPECIFIED); t.rt_gateway = addr(gateway.parse().map_err(bad)?); t.rt_flags = (libc::RTF_UP | libc::RTF_GATEWAY) as _; ok(libc::ioctl(fd, libc::SIOCADDRT as _, &t) as i64)? }
        } Ok(())
    }
    pub fn stop(again: bool) -> io::Result<()> { unsafe { libc::sync(); ok(libc::reboot(if again { libc::RB_AUTOBOOT } else { libc::RB_POWER_OFF }) as i64) } }
}
#[cfg(not(target_os = "linux"))] mod sys {
    use std::io; fn no() -> io::Result<()> { Err(io::Error::new(io::ErrorKind::Unsupported, "only on Linux")) }
    pub fn mount(_: &str, _: &str, _: &str) -> io::Result<()> { no() } pub fn load(_: &str) -> io::Result<()> { no() } pub fn network(_: &str, _: &str, _: i64, _: &str) -> io::Result<()> { no() } pub fn stop(_: bool) -> io::Result<()> { no() }
}
fn done(c: &mut Ctx, r: std::io::Result<()>, what: &str) -> u64 { let r = io(r, what); c.res(r, |_, _| (0, false)) }
pub const TABLE: &[(&str, F)] = &[
    ("Os.mount", |c, a| done(c, sys::mount(text(a[0]), text(a[1]), text(a[2])), text(a[1]))), ("Os.load_driver", |c, a| done(c, sys::load(text(a[0])), text(a[0]))),
    ("Os.network", |c, a| done(c, sys::network(text(a[0]), text(a[1]), a[2] as i64, text(a[3])), text(a[0]))), ("Os.power_off", |c, _| { c.flush(); done(c, sys::stop(false), "power off") }), ("Os.restart", |c, _| { c.flush(); done(c, sys::stop(true), "restart") }),
];
