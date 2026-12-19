//! A remote terminal's host as its header names it, short (iter-864's host label): `user@` and a DNS domain dropped; an address by its reverse-DNS name (`getnameinfo`, a name required), else the ssh config's `Host` alias for it, else the address, looked up once off the UI thread.

use std::collections::HashMap;
use std::net::IpAddr;
use std::sync::{Mutex, OnceLock};

/// Names found for addresses (`None`: being looked up, or none found).
fn cache() -> &'static Mutex<HashMap<String, Option<String>>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    CACHE.get_or_init(Mutex::default)
}

/// `host`'s short name: at once for a name, for an address once its lookup is in (the address
/// until then; the lookup starts on the first ask).
pub fn short(host: &str) -> String {
    let h = host.rsplit_once('@').map_or(host, |x| x.1);
    if h.parse::<IpAddr>().is_err() {
        return h.split('.').next().unwrap_or(h).to_string();
    }
    let mut known = cache().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(found) = known.get(h) {
        return found.clone().unwrap_or_else(|| h.to_string());
    }
    known.insert(h.to_string(), None);
    let addr = h.to_string();
    std::thread::spawn(move || {
        let config = std::env::var("HOME")
            .ok()
            .and_then(|home| std::fs::read_to_string(format!("{home}/.ssh/config")).ok());
        let found = name_of(reverse_dns(&addr), config.as_deref(), &addr);
        let mut known = cache().lock().unwrap_or_else(|e| e.into_inner());
        known.insert(addr, found);
    });
    h.to_string()
}

/// The first label of the reverse-DNS name (`hub1.tail.example.com` is "hub1"), else the ssh
/// config's alias for `addr`; never an address.
pub fn name_of(rdns: Option<String>, ssh_config: Option<&str>, addr: &str) -> Option<String> {
    let alias = ssh_config.and_then(|c| alias_of(c, addr));
    let named = [rdns, alias].into_iter().flatten();
    let named = named.map(|n| n.trim().to_string());
    let mut named = named.filter(|n| !n.is_empty() && n.parse::<IpAddr>().is_err());
    named
        .next()
        .map(|n| n.split('.').next().unwrap_or(&n).to_string())
}

/// The ssh config's `Host` alias whose `HostName` is `addr`.
fn alias_of(config: &str, addr: &str) -> Option<String> {
    let mut hosts: Vec<&str> = Vec::new();
    for line in config.lines() {
        let mut w = line.split_whitespace();
        match (w.next().map(str::to_ascii_lowercase).as_deref(), w.next()) {
            (Some("host"), Some(first)) => {
                let plain = |h: &&str| !h.contains(['*', '?', '!']);
                hosts = std::iter::once(first).chain(w).filter(plain).collect();
            }
            (Some("hostname"), Some(h)) if h == addr => {
                return hosts.first().map(|h| h.to_string());
            }
            _ => {}
        }
    }
    None
}

/// Reverse DNS of an address through libc's `getnameinfo` (a name required).
fn reverse_dns(addr: &str) -> Option<String> {
    let ip: IpAddr = addr.parse().ok()?;
    let mut host = [0 as libc::c_char; 1025];
    let len = host.len() as libc::socklen_t;
    let none = std::ptr::null_mut();
    // SAFETY: each sockaddr is zeroed then filled for its family and passed with its own size;
    // `host` is a writable buffer of `len` bytes that getnameinfo NUL-terminates on success.
    let rc = unsafe {
        match ip {
            IpAddr::V4(v) => {
                let mut sa: libc::sockaddr_in = std::mem::zeroed();
                sa.sin_family = libc::AF_INET as libc::sa_family_t;
                sa.sin_addr.s_addr = u32::from_ne_bytes(v.octets());
                let size = std::mem::size_of_val(&sa) as libc::socklen_t;
                let sa = (&raw const sa).cast::<libc::sockaddr>();
                libc::getnameinfo(sa, size, host.as_mut_ptr(), len, none, 0, libc::NI_NAMEREQD)
            }
            IpAddr::V6(v) => {
                let mut sa: libc::sockaddr_in6 = std::mem::zeroed();
                sa.sin6_family = libc::AF_INET6 as libc::sa_family_t;
                sa.sin6_addr.s6_addr = v.octets();
                let size = std::mem::size_of_val(&sa) as libc::socklen_t;
                let sa = (&raw const sa).cast::<libc::sockaddr>();
                libc::getnameinfo(sa, size, host.as_mut_ptr(), len, none, 0, libc::NI_NAMEREQD)
            }
        }
    };
    if rc != 0 {
        return None;
    }
    // SAFETY: on success the buffer holds a NUL-terminated name.
    let name = unsafe { std::ffi::CStr::from_ptr(host.as_ptr()) };
    let name = name.to_string_lossy().into_owned();
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_and_never_addresses() {
        assert_eq!(short("example@hub1.tail.net"), "hub1");
        assert_eq!(short("gpu-001"), "gpu-001");
        let config = "Host hub1 t\n  HostName 192.0.2.4\nHost *\n  User z\n";
        let table = [
            (Some("hub1.tail.net".into()), None, Some("hub1")),
            (None, Some(config), Some("hub1")),
            (Some("192.0.2.4".into()), Some(config), Some("hub1")),
            (None, Some("Host gpu\n HostName 10.0.0.9\n"), None),
            (None, None, None),
        ];
        for (rdns, cfg, want) in table {
            let got = name_of(rdns.clone(), cfg, "192.0.2.4");
            assert_eq!(got.as_deref(), want, "{rdns:?} {cfg:?}");
        }
        assert_eq!(reverse_dns("not an address"), None);
    }
}
