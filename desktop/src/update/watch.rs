//! Notices a newer build installed over the running binary: inotify on its folder (no polling),
//! a new file moved or written in under the binary's name with another inode than ours.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use futures::channel::mpsc::UnboundedSender;

/// The binary this process started from, read at startup (before anything replaces it).
#[derive(Clone, Debug)]
pub struct Install {
    pub exe: PathBuf,
    ino: (u64, u64),
}

impl Install {
    pub fn detect() -> Option<Install> {
        let exe = std::env::current_exe().ok()?;
        let ino = identity(&exe)?;
        Some(Install { exe, ino })
    }

    /// The installed file is another build than the one running.
    pub fn replaced(&self) -> bool {
        identity(&self.exe).is_some_and(|now| now != self.ino)
    }

    /// Sends once per build moved or written in at the binary's path, for the app's life;
    /// returns once the watch is in place, so no change after the call is missed.
    pub fn watch(&self, tx: UnboundedSender<()>) {
        crate::watch::file(&self.exe, crate::watch::REPLACED, tx);
    }
}

fn identity(path: &Path) -> Option<(u64, u64)> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.dev(), m.ino()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_build_moved_over_the_binary_is_seen() {
        let d = std::env::temp_dir().join(format!("valerie-update-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("valerie"), "old").unwrap();
        let ino = identity(&d.join("valerie")).unwrap();
        let i = Install {
            exe: d.join("valerie"),
            ino,
        };
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        i.watch(tx);
        assert!(!i.replaced());
        // other files, the next build's side file among them, send nothing
        std::fs::write(d.join("other"), "x").unwrap();
        std::fs::write(d.join("valerie.new"), "new").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(rx.try_recv().is_err(), "the other files are not the binary");
        // the build moved over the binary is seen (the app checks `replaced` on each one)
        std::fs::rename(d.join("valerie.new"), d.join("valerie")).unwrap();
        assert_eq!(
            futures::executor::block_on(futures::StreamExt::next(&mut rx)),
            Some(())
        );
        assert!(i.replaced());
        let _ = std::fs::remove_dir_all(&d);
    }
}
