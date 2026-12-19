//! Sends once per change to one file name in a folder: inotify on the folder (no polling), so a
//! save by rename, a symlink swapped by nix, or a write in place are all seen.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use futures::channel::mpsc::UnboundedSender;

/// A new file moved in under the name, or one closed after writing.
pub const REPLACED: u32 = libc::IN_MOVED_TO | libc::IN_CLOSE_WRITE;
/// [`REPLACED`], or a file (a symlink) created under the name.
pub const CHANGED: u32 = REPLACED | libc::IN_CREATE;

/// Sends `()` to `tx` for each `mask` event on `path`'s name, on a thread of its own until `tx`
/// closes; returns once the watch is in place, so no change after the call is missed.
pub fn file(path: &Path, mask: u32, tx: UnboundedSender<()>) {
    let (Some(dir), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    let (dir, name) = (dir.to_owned(), name.as_bytes().to_owned());
    let (placed, ready) = std::sync::mpsc::sync_channel(1);
    std::thread::spawn(move || {
        if let Err(e) = follow(&dir, &name, mask, &tx, &placed) {
            eprintln!("valerie: no watch on {}: {e}", dir.display());
        }
    });
    let _ = ready.recv();
}

fn follow(
    dir: &Path,
    name: &[u8],
    mask: u32,
    tx: &UnboundedSender<()>,
    placed: &std::sync::mpsc::SyncSender<()>,
) -> std::io::Result<()> {
    let err = std::io::Error::last_os_error;
    // SAFETY: plain syscalls on a descriptor this function owns; the buffer outlives each read.
    unsafe {
        let fd = libc::inotify_init1(libc::IN_CLOEXEC);
        if fd < 0 {
            let _ = placed.send(());
            return Err(err());
        }
        let path = CString::new(dir.as_os_str().as_bytes())?;
        let added = libc::inotify_add_watch(fd, path.as_ptr(), mask);
        let _ = placed.send(());
        if added < 0 {
            return Err(err());
        }
        let mut buf = [0u8; 4096];
        loop {
            let n = libc::read(fd, buf.as_mut_ptr().cast(), buf.len());
            if n < 0 {
                return Err(err());
            }
            if names(&buf[..n as usize]).any(|n| n == name) && tx.unbounded_send(()).is_err() {
                return Ok(());
            }
        }
    }
}

/// The file names in a read of inotify events.
fn names(mut buf: &[u8]) -> impl Iterator<Item = &[u8]> {
    const HEAD: usize = std::mem::size_of::<libc::inotify_event>();
    std::iter::from_fn(move || {
        let len = u32::from_ne_bytes(buf.get(12..16)?.try_into().ok()?) as usize;
        let name = buf.get(HEAD..HEAD + len)?;
        buf = &buf[HEAD + len..];
        Some(name.split(|b| *b == 0).next().unwrap_or_default())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::StreamExt;

    #[test]
    fn edits_saves_and_symlink_swaps_are_seen() {
        let d = std::env::temp_dir().join(format!("valerie-watch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("config.toml");
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        file(&f, CHANGED, tx);
        let next = |rx: &mut futures::channel::mpsc::UnboundedReceiver<()>| {
            futures::executor::block_on(rx.next())
        };
        std::fs::write(d.join("other.toml"), "x").unwrap();
        std::fs::write(&f, "theme = \"dark\"\n").unwrap();
        assert_eq!(next(&mut rx), Some(()), "a write in place");
        while rx.try_recv().is_ok() {}
        std::fs::write(d.join("store"), "theme = \"light\"\n").unwrap();
        std::fs::remove_file(&f).unwrap();
        std::os::unix::fs::symlink(d.join("store"), &f).unwrap();
        assert_eq!(next(&mut rx), Some(()), "nix's symlink");
        let _ = std::fs::remove_dir_all(&d);
    }
}
