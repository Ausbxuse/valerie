//! The server's one inotify setup: a stream of file events whose watches are added through
//! `watches()` (`changes`), or already watching one folder (`folder`).

use std::path::Path;

use inotify::{EventStream, Inotify, WatchMask};

/// A file event stream; add watches with `.watches().add(dir, mask)`.
pub type Changes = EventStream<[u8; 4096]>;

/// A new event stream, watching nothing yet; `None` when inotify is unavailable.
pub fn changes() -> Option<Changes> {
    Inotify::init().ok()?.into_event_stream([0u8; 4096]).ok()
}

/// Events in `dir` that `mask` names; `None` when it can't be watched.
pub fn folder(dir: &Path, mask: WatchMask) -> Option<Changes> {
    let changes = changes()?;
    changes.watches().add(dir, mask).ok()?;
    Some(changes)
}

/// A fresh install may precede the first use of Claude, Codex or the notes folder.
/// Watch the nearest existing ancestor until the directory appears, without creating
/// another program's files or repeatedly scanning the user's home.
pub async fn directory(dir: &Path) -> Option<()> {
    use futures::StreamExt;
    while !dir.is_dir() {
        let parent = dir.ancestors().skip(1).find(|p| p.is_dir())?;
        let next = dir.strip_prefix(parent).ok()?.iter().next()?;
        let mut events = folder(parent, WatchMask::CREATE | WatchMask::MOVED_TO)?;
        if parent.join(next).is_dir() {
            continue;
        }
        while events.next().await?.ok()?.name.as_deref() != Some(next) {}
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    #[tokio::test]
    async fn starts_before_the_first_session_or_its_parent_exists() {
        let home = std::env::temp_dir().join(format!("valerie-first-use-{}", std::process::id()));
        let sessions = home.join(".claude/sessions");
        std::fs::create_dir(&home).unwrap();
        let wait = super::directory(&sessions);
        tokio::pin!(wait);
        assert!(futures::poll!(&mut wait).is_pending());
        assert!(!home.join(".claude").exists());
        std::fs::create_dir_all(&sessions).unwrap();
        let seen = tokio::time::timeout(Duration::from_secs(2), wait).await;
        std::fs::remove_dir_all(home).unwrap();
        assert_eq!(seen.unwrap(), Some(()));
    }
}
