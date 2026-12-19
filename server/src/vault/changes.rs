//! The vault's change feed: paths the watch saw, gathered a moment (a sync writes many at once)
//! into one batch with the vault's new stamp, broadcast to the change stream, `/wait` and the
//! vault's git.

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use tokio::sync::{broadcast, mpsc, watch};
use tokio::time::{timeout_at, Instant};
use valerie_proto::sync::VaultChanged;

use super::{HOME, TIMES};

/// How long after a change others are gathered into its batch.
const GATHER: Duration = Duration::from_millis(300);
/// Paths one `Vault` event names at most.
const MAX_PATHS: usize = 50;

#[derive(Clone, Debug)]
pub struct Batch {
    /// From the vault's root, sorted.
    pub paths: Vec<String>,
    pub stamp: String,
}

#[derive(Clone)]
pub struct Feed {
    pub batches: broadcast::Sender<Arc<Batch>>,
    pub stamp: watch::Receiver<String>,
}

/// The feed of the vault at `root`, from the paths its watch sends to `paths`.
pub fn start(root: PathBuf, mut paths: mpsc::UnboundedReceiver<String>) -> Feed {
    let (batches, _) = broadcast::channel(64);
    let (stamp_tx, stamp_rx) = watch::channel(stamp(&root));
    let tx = batches.clone();
    tokio::spawn(async move {
        while let Some(first) = paths.recv().await {
            let mut seen = BTreeSet::from([first]);
            let until = Instant::now() + GATHER;
            while let Ok(Some(p)) = timeout_at(until, paths.recv()).await {
                seen.insert(p);
            }
            let r = root.clone();
            let now = tokio::task::spawn_blocking(move || stamp(&r)).await;
            let now = now.unwrap_or_default();
            stamp_tx.send_replace(now.clone());
            let paths = seen.into_iter().collect();
            let _ = tx.send(Arc::new(Batch { paths, stamp: now }));
        }
    });
    Feed {
        batches,
        stamp: stamp_rx,
    }
}

/// Every file's path, size and change time (hidden ones and links left out), hashed: it
/// differs as soon as anything in the vault is written, moved or removed.
pub fn stamp(root: &Path) -> String {
    fn walk(dir: &Path, h: &mut impl Hasher) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        let mut entries: Vec<_> = entries.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let Ok(kind) = e.file_type() else { continue };
            if e.file_name().to_string_lossy().starts_with('.') || kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                walk(&e.path(), h);
            } else if let Ok(meta) = e.metadata() {
                (e.path(), meta.len(), meta.modified().ok()).hash(h);
            }
        }
    }
    let mut h = std::collections::hash_map::DefaultHasher::new();
    walk(root, &mut h);
    format!("{:016x}", h.finish())
}

impl Batch {
    pub fn event(&self) -> VaultChanged {
        let todos = self.paths.iter().any(|p| p == HOME || p == TIMES);
        VaultChanged {
            paths: self.paths.iter().take(MAX_PATHS).cloned().collect(),
            more: self.paths.len() > MAX_PATHS,
            stamp: self.stamp.clone(),
            todos,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stamp_moves_with_any_visible_file() {
        let root = std::env::temp_dir().join(format!("valerie-stamp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join(".valkrie")).unwrap();
        let first = stamp(&root);
        std::fs::write(root.join(".valkrie/x"), "hidden").unwrap();
        assert_eq!(stamp(&root), first);
        std::fs::create_dir_all(root.join("Notes")).unwrap();
        std::fs::write(root.join("Notes/A.md"), "a").unwrap();
        let second = stamp(&root);
        assert_ne!(second, first);
        super::super::file::move_to(&root.join("Notes/A.md"), &root.join("A.md")).unwrap();
        assert_ne!(stamp(&root), second);
        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn an_event_names_at_most_fifty_paths() {
        let paths: Vec<String> = (0..60).map(|i| format!("n{i:02}.md")).collect();
        let e = Batch {
            paths,
            stamp: "s".into(),
        }
        .event();
        assert!(e.more && e.paths.len() == 50 && !e.todos);
        let e = Batch {
            paths: vec![HOME.into()],
            stamp: "s".into(),
        }
        .event();
        assert!(e.todos && !e.more);
    }
}
