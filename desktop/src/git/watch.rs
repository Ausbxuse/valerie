//! Follows one folder's git state: read once, then again each time the repository's HEAD, index or branch refs change (inotify, no polling); ends when the `Watch` is dropped.

use std::ffi::CString;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};

use super::status::{self, GitStatus};

/// Keeps the watching thread alive; dropping it ends the thread.
pub struct Watch {
    _stop: OwnedFd,
}

/// `dir`'s git state now and after every change; nothing is sent outside a repository.
pub fn watch(dir: &str) -> (Option<Watch>, UnboundedReceiver<GitStatus>) {
    let (tx, rx) = unbounded();
    let dir = PathBuf::from(dir);
    let Some(git) = status::git_dir(&dir) else {
        return (None, rx);
    };
    let mut fds = [0; 2];
    // SAFETY: `fds` holds two ints for pipe2 to fill.
    if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
        return (None, rx);
    }
    // SAFETY: pipe2 succeeded, so both are open descriptors owned only here.
    let (stop_rx, stop_tx) =
        unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    std::thread::spawn(move || follow(&dir, &git, &stop_rx, &tx));
    (Some(Watch { _stop: stop_tx }), rx)
}

fn follow(dir: &Path, git: &Path, stop: &OwnedFd, tx: &UnboundedSender<GitStatus>) {
    let Some(ino) = inotify(git) else { return };
    let mut last = None;
    loop {
        let now = status::read(dir);
        if now != last {
            if let Some(s) = now.clone()
                && tx.unbounded_send(s).is_err()
            {
                return;
            }
            last = now;
        }
        if !wait(&ino, stop) {
            return;
        }
    }
}

/// Watches the git folder (HEAD, index) and its branch refs.
fn inotify(git: &Path) -> Option<OwnedFd> {
    // SAFETY: plain syscall; the result is checked before use.
    let fd = unsafe { libc::inotify_init1(libc::IN_CLOEXEC | libc::IN_NONBLOCK) };
    if fd < 0 {
        return None;
    }
    // SAFETY: a fresh descriptor owned only here.
    let fd = unsafe { OwnedFd::from_raw_fd(fd) };
    let mask = libc::IN_CLOSE_WRITE | libc::IN_MOVED_TO | libc::IN_CREATE | libc::IN_DELETE;
    for path in [git.to_path_buf(), git.join("refs/heads")] {
        let c = CString::new(path.as_os_str().as_encoded_bytes()).ok()?;
        // SAFETY: `c` is a valid C string for the call's duration.
        unsafe { libc::inotify_add_watch(fd.as_raw_fd(), c.as_ptr(), mask) };
    }
    Some(fd)
}

/// Blocks until a change other than a lock file's, then drains the burst; false once stopped.
fn wait(ino: &OwnedFd, stop: &OwnedFd) -> bool {
    let mut buf = [0u8; 4096];
    loop {
        let mut fds = [ino, stop].map(|f| libc::pollfd {
            fd: f.as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        });
        // SAFETY: `fds` is a valid array of two pollfd.
        if unsafe { libc::poll(fds.as_mut_ptr(), 2, -1) } < 0 || fds[1].revents != 0 {
            return false;
        }
        let mut real = false;
        loop {
            // SAFETY: reads into `buf`, at most its length.
            let n = unsafe { libc::read(ino.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            real |= names(&buf[..n as usize])
                .iter()
                .any(|n| !n.ends_with(".lock"));
        }
        if real {
            return true;
        }
    }
}

/// The file names in a buffer of inotify events.
fn names(mut buf: &[u8]) -> Vec<String> {
    let head = std::mem::size_of::<libc::inotify_event>();
    let mut out = Vec::new();
    while buf.len() >= head {
        let len = u32::from_ne_bytes([buf[12], buf[13], buf[14], buf[15]]) as usize;
        let name = buf.get(head..head + len).unwrap_or_default();
        let name = name.split(|&b| b == 0).next().unwrap_or_default();
        out.push(String::from_utf8_lossy(name).into_owned());
        buf = buf.get(head + len..).unwrap_or_default();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_commit_is_seen_without_polling() {
        let dir = std::env::temp_dir().join(format!("valerie-git-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let git = |args: &[&str]| {
            std::process::Command::new("git")
                .arg("-C")
                .arg(&dir)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output()
                .unwrap();
        };
        git(&["init", "-q", "-b", "one"]);
        let (w, mut rx) = watch(dir.to_str().unwrap());
        assert!(w.is_some());
        let first = futures::executor::block_on(futures::StreamExt::next(&mut rx)).unwrap();
        assert_eq!(first.branch, "one");
        git(&["checkout", "-q", "-b", "two"]);
        let next = futures::executor::block_on(futures::StreamExt::next(&mut rx)).unwrap();
        assert_eq!(next.branch, "two");
        drop(w);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
