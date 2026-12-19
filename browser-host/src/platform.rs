//! The display and GPU around the host: Wayland/X11 probing, iGPU pinning, hiding the dGPU.

use super::*;

/// A Wayland display this process can connect to (Chromium's ozone backend does
/// the connecting; it only ever gets buffers from it, OSR shows no window).
pub(crate) fn wayland_available() -> bool {
    let Some(d) = std::env::var_os("WAYLAND_DISPLAY").filter(|d| !d.is_empty()) else { return false };
    let d = PathBuf::from(d);
    let path = if d.is_absolute() {
        d
    } else {
        match std::env::var_os("XDG_RUNTIME_DIR") {
            Some(r) => PathBuf::from(r).join(d),
            None => return false,
        }
    };
    // a live socket, not a stale file
    std::os::unix::net::UnixStream::connect(path).is_ok()
}

/// The local X socket path for a `DISPLAY` like `:0` or `:1.0`; None for a
/// remote `host:n` (trusted, not probed) or an unparsable value.
pub(crate) fn x11_local_socket(display: &str) -> Option<Result<PathBuf, ()>> {
    let rest = display.strip_prefix(':')?;
    let n = rest.split('.').next().unwrap_or("");
    if n.is_empty() || !n.bytes().all(|b| b.is_ascii_digit()) {
        return Some(Err(()));
    }
    Some(Ok(PathBuf::from(format!("/tmp/.X11-unix/X{n}"))))
}

/// An X display this process can connect to (`DISPLAY` set; for a local `:n` its
/// socket is live; a remote `host:n` is trusted).
pub(crate) fn x11_available() -> bool {
    let Some(d) = std::env::var("DISPLAY").ok().filter(|d| !d.is_empty()) else { return false };
    if !d.contains(':') {
        return false;
    }
    match x11_local_socket(&d) {
        None => true,
        Some(Err(())) => false,
        Some(Ok(p)) => std::os::unix::net::UnixStream::connect(p).is_ok(),
    }
}

pub(crate) fn dmabuf_on() -> bool {
    pub(crate) static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("VALERIE_BROWSER_DMABUF").is_ok_and(|v| v == "1")
            && match std::env::var("VALERIE_BROWSER_OZONE").as_deref() {
                Ok("x11") => x11_available(),
                Ok("wayland") | Err(_) => wayland_available(),
                Ok(_) => true,
            }
    })
}

pub(crate) fn pin_igpu() {
    if dmabuf_on() && std::env::var_os("VK_ICD_FILENAMES").is_none() {
        let icd = "/run/opengl-driver/share/vulkan/icd.d/intel_icd.x86_64.json";
        if std::path::Path::new(icd).is_file() {
            // SAFETY: first thing in main, before any thread exists
            unsafe { std::env::set_var("VK_ICD_FILENAMES", icd) };
        }
    }
    if std::env::var_os("__EGL_VENDOR_LIBRARY_FILENAMES").is_some() {
        return;
    }
    let mesa = "/run/opengl-driver/share/glvnd/egl_vendor.d/50_mesa.json";
    if std::path::Path::new(mesa).is_file() {
        // SAFETY: first thing in main, before any thread exists
        unsafe { std::env::set_var("__EGL_VENDOR_LIBRARY_FILENAMES", mesa) };
    }
}

/// Mesa's EGL/Vulkan device probing opens EVERY /dev/dri render node, and opening the
/// NVIDIA one resumes the dGPU (+14 W) even though everything then runs on the iGPU:
/// with `--use-angle=gl-egl` the GPU process opened renderD129/card1 four times at
/// each start (strace, 2026-12-07). The host runs in its own user+mount namespace
/// (Chromium's sandbox nests inside) where every non-Intel DRM node is `/dev/null`.
/// Needs unprivileged user namespaces, else it does nothing. VALERIE_BROWSER_HIDE_DGPU=0
/// turns it off. Must run before any thread exists.
pub(crate) fn hide_dgpu() {
    if std::env::var("VALERIE_BROWSER_HIDE_DGPU").is_ok_and(|v| v == "0") {
        return;
    }
    let Ok(rd) = std::fs::read_dir("/dev/dri") else { return };
    let mut hide: Vec<(PathBuf, String)> = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if !(name.starts_with("renderD") || name.starts_with("card")) {
            continue;
        }
        use std::os::unix::fs::{FileTypeExt, MetadataExt};
        let Ok(md) = std::fs::metadata(e.path()) else { continue };
        if !md.file_type().is_char_device() {
            continue;
        }
        let rdev = md.rdev();
        // glibc's major/minor
        let (maj, min) = (((rdev >> 8) & 0xfff) | ((rdev >> 32) & !0xfff), (rdev & 0xff) | ((rdev >> 12) & !0xff));
        let vendor = std::fs::read_to_string(format!("/sys/dev/char/{maj}:{min}/device/vendor")).unwrap_or_default();
        // keep Intel (0x8086); an unreadable vendor is left alone
        if !vendor.trim().is_empty() && vendor.trim() != "0x8086" {
            hide.push((e.path(), vendor.trim().to_string()));
        }
    }
    if hide.is_empty() {
        return;
    }
    // SAFETY: plain syscalls in a process that has no other thread yet
    unsafe {
        let (uid, gid) = (libc::getuid(), libc::getgid());
        if libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNS) != 0 {
            return;
        }
        let _ = std::fs::write("/proc/self/setgroups", "deny");
        if std::fs::write("/proc/self/uid_map", format!("{uid} {uid} 1")).is_err()
            || std::fs::write("/proc/self/gid_map", format!("{gid} {gid} 1")).is_err()
        {
            return;
        }
        let root = std::ffi::CString::new("/").unwrap();
        libc::mount(std::ptr::null(), root.as_ptr(), std::ptr::null(), libc::MS_REC | libc::MS_PRIVATE, std::ptr::null());
        let null = std::ffi::CString::new("/dev/null").unwrap();
        for (path, _) in &hide {
            let Ok(p) = std::ffi::CString::new(path.to_string_lossy().as_bytes()) else { continue };
            libc::mount(null.as_ptr(), p.as_ptr(), std::ptr::null(), libc::MS_BIND, std::ptr::null());
        }
    }
}

#[cfg(test)]
mod x11_display_tests {
    use super::x11_local_socket;
    use std::path::PathBuf;

    #[test]
    fn display_parsing() {
        assert_eq!(x11_local_socket(":0"), Some(Ok(PathBuf::from("/tmp/.X11-unix/X0"))));
        assert_eq!(x11_local_socket(":12.1"), Some(Ok(PathBuf::from("/tmp/.X11-unix/X12"))));
        assert_eq!(x11_local_socket("host:0"), None);
        assert_eq!(x11_local_socket(":"), Some(Err(())));
        assert_eq!(x11_local_socket(":x"), Some(Err(())));
    }
}
