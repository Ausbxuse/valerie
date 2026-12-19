//! The vault's one watch (inotify on its folders, no polling): Home.md's lines re-read when
//! Home.md or Home.times changes, each written, moved or removed note re-read for the link index,
//! and every changed path (hidden ones left out) told to the vault's change feed.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use futures::StreamExt;
use inotify::{EventMask, WatchDescriptor, WatchMask, Watches};
use tokio::sync::{mpsc, watch};
use valerie_proto::vault::TodoLine;

use super::index::{is_note, Index};
use super::{file, HOME, TIMES};

/// How deep the watch follows folders (as the index's scan).
const DEPTH: usize = 12;

/// Home.md's lines, kept current, and the link index kept current with every note; each
/// changed path (from the root) sent to `changed`.
pub fn start(
    root: PathBuf,
    index: Arc<Index>,
    changed: mpsc::UnboundedSender<String>,
) -> watch::Receiver<Vec<TodoLine>> {
    let (tx, rx) = watch::channel(file::lines(&root));
    tokio::spawn(async move {
        let Some((mut changes, mut dirs)) = watch_root(&root, &tx).await else {
            return;
        };
        let mut watches = changes.watches();
        let now = file::lines(&root);
        tx.send_if_modified(|list| (*list != now).then(|| *list = now).is_some());
        let all = index.clone();
        tokio::task::spawn_blocking(move || all.refresh_dir(Path::new("")));
        loop {
            let change = tokio::select! {
                change = changes.next() => change,
                _ = tx.closed() => return,
            };
            let Some(Ok(change)) = change else { return };
            let (Some(dir), Some(name)) = (dirs.get(&change.wd), &change.name) else {
                continue;
            };
            let name = name.to_string_lossy();
            let rel = dir.join(name.as_ref());
            let home = dir.as_os_str().is_empty() && (name == HOME || name == TIMES);
            if !name.starts_with('.') {
                let _ = changed.send(rel.to_string_lossy().into_owned());
            }
            if change.mask.contains(EventMask::ISDIR) {
                if name.starts_with('.') {
                    continue;
                }
                let made = EventMask::CREATE | EventMask::MOVED_TO;
                if change.mask.intersects(made) {
                    let depth = rel.components().count();
                    add(
                        &mut watches,
                        &mut dirs,
                        &root.join(&rel),
                        rel.clone(),
                        depth,
                    );
                }
                let index = index.clone();
                tokio::task::spawn_blocking(move || index.refresh_dir(&rel));
            } else if is_note(&name) {
                let index = index.clone();
                tokio::task::spawn_blocking(move || index.refresh(&rel));
            }
            if home {
                let now = file::lines(&root);
                tx.send_if_modified(|list| (*list != now).then(|| *list = now).is_some());
            }
        }
    });
    rx
}

/// Stay subscribed even if the user has yet to create their first note.
async fn watch_root(
    root: &Path,
    tx: &watch::Sender<Vec<TodoLine>>,
) -> Option<(crate::notify::Changes, HashMap<WatchDescriptor, PathBuf>)> {
    tokio::select! {
        Some(()) = crate::notify::directory(root) => (),
        _ = tx.closed() => return None,
    }
    let changes = crate::notify::changes()?;
    let mut dirs = HashMap::new();
    if !add(&mut changes.watches(), &mut dirs, root, PathBuf::new(), 0) {
        eprintln!("valerie-server: can't watch the vault {}", root.display());
        return None;
    }
    Some((changes, dirs))
}

/// Watches `dir` (`rel` from the root) and the folders under it but hidden ones; false when
/// `dir` itself can't be watched.
fn add(
    watches: &mut Watches,
    dirs: &mut HashMap<WatchDescriptor, PathBuf>,
    dir: &Path,
    rel: PathBuf,
    depth: usize,
) -> bool {
    let mask = WatchMask::CLOSE_WRITE
        | WatchMask::MOVED_TO
        | WatchMask::MOVED_FROM
        | WatchMask::CREATE
        | WatchMask::DELETE;
    let Ok(wd) = watches.add(dir, mask) else {
        return false;
    };
    dirs.insert(wd, rel.clone());
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    for e in entries.flatten() {
        let name = e.file_name();
        let hidden = name.to_string_lossy().starts_with('.');
        if !hidden && depth < DEPTH && e.file_type().is_ok_and(|t| t.is_dir()) {
            add(watches, dirs, &e.path(), rel.join(&name), depth + 1);
        }
    }
    true
}
