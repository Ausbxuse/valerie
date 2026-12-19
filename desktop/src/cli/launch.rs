//! A start from the app grid or the dock (iter-864 app/launch.rs): stderr nobody reads (closed,
//! /dev/null, the journal's socket) goes to `$XDG_STATE_HOME/valerie/valerie.log` (rotated past
//! 8 MiB), and a launcher's `/` working directory becomes `$HOME`, where new terminals start.
//! Started from a shell nothing changes.

use std::io::{IsTerminal, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::FileTypeExt;
use std::path::{Path, PathBuf};

/// Rotated to `valerie.log.1` past this size.
const LOG_MAX: u64 = 8 << 20;

/// First thing in `main`, before any thread exists (it changes fds 1 and 2 and the directory).
pub fn prepare() {
    let tty = std::io::stdin().is_terminal() || std::io::stderr().is_terminal();
    let logged = unclaimed().then(redirect).flatten();
    if !tty {
        let cwd = std::env::current_dir().ok();
        let home = std::env::var_os("HOME").map(PathBuf::from);
        if let Some(d) = launch_dir(cwd.as_deref(), home.as_deref()) {
            let _ = std::env::set_current_dir(d);
        }
    }
    if let Some(log) = logged {
        let now = chrono::Local::now().format("%F %T");
        let cwd = std::env::current_dir().unwrap_or_default();
        let _ = writeln!(
            std::io::stderr(),
            "--- valerie {now} pid {} cwd {} (log {})",
            std::process::id(),
            cwd.display(),
            log.display()
        );
    }
}

/// stderr nobody reads: a character device that isn't a terminal, a socket, or closed.
fn unclaimed() -> bool {
    let fd = std::io::stderr().as_raw_fd();
    match std::fs::metadata(format!("/proc/self/fd/{fd}")) {
        Ok(m) => {
            let t = m.file_type();
            (t.is_char_device() && !std::io::stderr().is_terminal()) || t.is_socket()
        }
        Err(_) => true,
    }
}

fn redirect() -> Option<PathBuf> {
    let dir = crate::shim::setup::state_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("valerie.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > LOG_MAX) {
        let _ = std::fs::rename(&path, dir.join("valerie.log.1"));
    }
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .ok()?;
    // SAFETY: fd duplication onto stdout/stderr before any thread exists; 1 and 2 keep the file
    // open after `f` closes its own fd.
    unsafe {
        libc::dup2(f.as_raw_fd(), 1);
        libc::dup2(f.as_raw_fd(), 2);
    }
    Some(path)
}

/// `$HOME` when the launcher left us in `/` or nowhere; else the directory stays.
fn launch_dir(cwd: Option<&Path>, home: Option<&Path>) -> Option<PathBuf> {
    match cwd {
        Some(c) if c != Path::new("/") => None,
        _ => home.filter(|h| h.is_dir()).map(Path::to_path_buf),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launcher_in_the_root_starts_at_home() {
        let home = std::env::temp_dir();
        let h = Some(home.as_path());
        assert_eq!(launch_dir(Some(Path::new("/")), h), Some(home.clone()));
        assert_eq!(launch_dir(None, h), Some(home.clone()));
        assert_eq!(launch_dir(Some(Path::new("/srv")), h), None);
        assert_eq!(launch_dir(Some(Path::new("/")), None), None);
    }
}
