//! The zero-copy (dmabuf) path: the side socket, reading frames back, the fallback watchdog.

use super::*;

pub(crate) static ACCEL_FRAMES: AtomicU64 = AtomicU64::new(0);
pub(crate) static SENT: AtomicU64 = AtomicU64::new(0);
pub(crate) static RELEASED: AtomicU64 = AtomicU64::new(0);

/// The side socket valerie passed (`VALERIE_BROWSER_SOCK` = its fd number), once.
pub(crate) fn side_socket() -> Option<i32> {
    pub(crate) static S: OnceLock<Option<i32>> = OnceLock::new();
    *S.get_or_init(|| {
        let fd: i32 = std::env::var("VALERIE_BROWSER_SOCK").ok()?.parse().ok()?;
        if !dmabuf_on() {
            return None;
        }
        // SAFETY: fcntl on an inherited fd; CEF's children must not inherit it
        unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) };
        // releases: the app is done with buffer `seq`
        std::thread::spawn(move || {
            while let Some(_seq) = wire::dmabuf::recv_release(fd) {
                RELEASED.fetch_add(1, Ordering::Relaxed);
            }
        });
        Some(fd)
    })
}

unsafe extern "C" {
    fn mmap(addr: *mut u8, len: usize, prot: i32, flags: i32, fd: i32, off: i64) -> *mut u8;
    fn munmap(addr: *mut u8, len: usize) -> i32;
    fn ioctl(fd: i32, req: u64, ...) -> i32;
}

/// Copies a linear dmabuf's `w` x `h` BGRA rows (`stride` apart) into `out`, packed.
pub(crate) fn dmabuf_read(fd: i32, offset: usize, stride: usize, w: usize, h: usize, out: &mut Vec<u8>) -> bool {
    const DMA_BUF_IOCTL_SYNC: u64 = 0x4008_6200;
    let len = offset + stride * h;
    // SAFETY: a read-only shared mapping of a dmabuf CEF keeps open for this callback
    unsafe {
        let m = mmap(std::ptr::null_mut(), len, 1, 1, fd, 0);
        if m as isize == -1 {
            return false;
        }
        let start: u64 = 1; // SYNC_START | SYNC_READ
        let end: u64 = 5; // SYNC_END | SYNC_READ
        ioctl(fd, DMA_BUF_IOCTL_SYNC, &start as *const u64);
        out.reserve_exact(w * h * 4);
        for row in 0..h {
            out.extend_from_slice(std::slice::from_raw_parts(m.add(offset + row * stride), w * 4));
        }
        ioctl(fd, DMA_BUF_IOCTL_SYNC, &end as *const u64);
        munmap(m, len);
    }
    true
}

/// Rate-limited (1/s) log of what CEF handed over.
pub(crate) fn dmabuf_log(n: u64, i: &AcceleratedPaintInfo) {
    pub(crate) static LAST: Mutex<Option<(std::time::Instant, u64)>> = Mutex::new(None);
    let now = std::time::Instant::now();
    let mut last = LAST.lock().unwrap();
    let (t0, n0) = last.unwrap_or((now, 0));
    if last.is_none() || now.duration_since(t0) >= Duration::from_secs(1) {
        let fps = (n - n0) as f64 / now.duration_since(t0).as_secs_f64().max(1e-6);
        let mut pl = String::new();
        for p in i.planes.iter().take(i.plane_count.max(0) as usize) {
            pl += &format!(" [fd={} stride={} offset={} size={}]", p.fd, p.stride, p.offset, p.size);
        }
        eprintln!(
            "dmabuf-frame: n={n} fps={fps:.1} planes={}{pl} format={:?} modifier={:#x} coded={}x{} visible={}x{}",
            i.plane_count, i.format, i.modifier, i.extra.coded_size.width, i.extra.coded_size.height,
            i.extra.visible_rect.width, i.extra.visible_rect.height
        );
        *last = Some((now, n));
    }
}

/// Commands to replay after the fallback re-exec: what shapes the browsers.
pub(crate) static REPLAY: Mutex<Vec<Cmd>> = Mutex::new(Vec::new());
pub(crate) static FIRST_OPEN: Mutex<Option<std::time::Instant>> = Mutex::new(None);

pub(crate) fn record_cmd(c: &Cmd) {
    match c {
        Cmd::Open { .. } => {
            FIRST_OPEN.lock().unwrap().get_or_insert_with(std::time::Instant::now);
        }
        Cmd::Resize { .. } | Cmd::Navigate { .. } | Cmd::Close { .. } | Cmd::Focus { .. } | Cmd::Hidden { .. } | Cmd::Rate { .. } | Cmd::Scheme { .. } => {}
        _ => return,
    }
    REPLAY.lock().unwrap().push(c.clone());
}

/// dmabuf mode, then no frame within 2 s of the first (shown) browser: the
/// Wayland path is not working here. Restart as the headless CPU host and
/// replay the commands, so valerie sees only a second `Ready`.
pub(crate) fn dmabuf_watchdog() {
    loop {
        std::thread::sleep(Duration::from_millis(250));
        let Some(t) = *FIRST_OPEN.lock().unwrap() else { continue };
        if ACCEL_FRAMES.load(Ordering::Relaxed) > 0 {
            return;
        }
        if t.elapsed() < Duration::from_secs(2) {
            continue;
        }
        // a browser the app hid paints nothing: not a failure
        let log = REPLAY.lock().unwrap().clone();
        let mut hidden: BTreeMap<Id, bool> = BTreeMap::new();
        for c in &log {
            match c {
                Cmd::Open { id, .. } => {
                    hidden.insert(*id, false);
                }
                Cmd::Hidden { id, hidden: x } => {
                    hidden.insert(*id, *x);
                }
                Cmd::Close { id } => {
                    hidden.remove(id);
                }
                _ => {}
            }
        }
        if hidden.values().all(|x| *x) {
            continue;
        }
        eprintln!("dmabuf: no frame in 2 s; restarting on the CPU path");
        let path = std::env::temp_dir().join(format!("valerie-browser-replay-{}", std::process::id()));
        let mut text = String::new();
        for c in &log {
            text += &serde_json_line(c);
        }
        if std::fs::write(&path, text).is_err() {
            return;
        }
        use std::os::unix::process::CommandExt;
        let err = std::process::Command::new(std::env::current_exe().unwrap_or_else(|_| "valerie-browser".into()))
            .args(std::env::args_os().skip(1))
            .env("VALERIE_BROWSER_DMABUF", "0")
            .env("VALERIE_BROWSER_REPLAY", &path)
            .exec();
        eprintln!("dmabuf: re-exec failed: {err}");
        return;
    }
}

pub(crate) fn serde_json_line(c: &Cmd) -> String {
    let mut v = Vec::new();
    let _ = wire::write_cmd(&mut v, c);
    String::from_utf8_lossy(&v).into_owned()
}
