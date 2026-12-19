//! The archive's watcher: inotify on `~/.claude`, its `projects` folder and each project's, so a
//! transcript written, made, moved or removed is read on (a burst of writes settles first); a new
//! folder or a lost event finds every transcript again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures::StreamExt;
use inotify::{EventMask, WatchDescriptor, WatchMask};
use tokio::sync::watch as signal;
use tokio::time::Instant;

use super::index::Index;
use super::Archive;
use crate::notify::{self, Changes};

/// How long a transcript's writes settle before it is read on.
const SETTLE: Duration = Duration::from_millis(250);

pub fn start(claude: PathBuf) -> Archive {
    let index = Arc::new(Mutex::new(Index::new(claude.clone())));
    let (ready_tx, ready) = signal::channel(false);
    let changes = notify::changes();
    let watched = Arc::new(AtomicBool::new(changes.is_some()));
    let archive = Archive {
        index: index.clone(),
        ready,
        watched,
    };
    tokio::spawn(async move {
        // (watched before the first reading, so no write between is missed)
        let mut dirs = HashMap::new();
        if let Some(changes) = &changes {
            dirs = watch_all(changes, &claude);
        }
        apply(&index, None).await;
        let _ = ready_tx.send(true);
        let Some(mut changes) = changes else {
            return;
        };
        if dirs.is_empty() && notify::directory(&claude).await.is_some() {
            dirs = watch_all(&changes, &claude);
            apply(&index, None).await;
        }
        let mut touched = Some(HashSet::new());
        let mut due: Option<Instant> = None;
        loop {
            let wake = due.unwrap_or_else(|| Instant::now() + Duration::from_secs(86400));
            tokio::select! {
                event = changes.next() => {
                    let Some(Ok(event)) = event else { return };
                    let dir = dirs.get(&event.wd);
                    let path = dir.zip(event.name).map(|(d, n)| d.join(n));
                    let lost = event.mask.intersects(EventMask::Q_OVERFLOW | EventMask::ISDIR);
                    match (lost, path, touched.as_mut()) {
                        (false, Some(path), Some(t)) => _ = t.insert(path),
                        (true, _, _) => touched = None,
                        _ => {}
                    }
                    due.get_or_insert(Instant::now() + SETTLE);
                }
                _ = tokio::time::sleep_until(wake), if due.is_some() => {
                    due = None;
                    if touched.is_none() {
                        dirs = watch_all(&changes, &claude);
                    }
                    apply(&index, touched.replace(HashSet::new())).await;
                }
            }
        }
    });
    archive
}

/// Reads on the `touched` transcripts (`None`: every one, found again).
async fn apply(index: &Arc<Mutex<Index>>, touched: Option<HashSet<PathBuf>>) {
    let index = index.clone();
    let _ = tokio::task::spawn_blocking(move || {
        let mut index = index.lock().unwrap_or_else(|e| e.into_inner());
        match touched {
            Some(paths) => paths.iter().for_each(|p| index.touched(p)),
            None => index.rescan(),
        }
    })
    .await;
}

/// Watches `claude` (for `projects` made), `projects` (for project folders) and every project
/// folder (for its transcripts); each watched folder by its watch.
fn watch_all(changes: &Changes, claude: &Path) -> HashMap<WatchDescriptor, PathBuf> {
    let projects = claude.join("projects");
    let folders =
        WatchMask::CREATE | WatchMask::MOVED_TO | WatchMask::DELETE | WatchMask::MOVED_FROM;
    let files = folders | WatchMask::MODIFY;
    let mut dirs = HashMap::new();
    let mut add = |dir: &Path, mask| {
        if let Ok(wd) = changes.watches().add(dir, mask | WatchMask::ONLYDIR) {
            dirs.insert(wd, dir.to_path_buf());
        }
    };
    add(claude, folders);
    add(&projects, folders);
    let Ok(read) = std::fs::read_dir(&projects) else {
        return dirs;
    };
    for dir in read.flatten() {
        if dir.file_type().is_ok_and(|t| t.is_dir()) {
            add(&dir.path(), files);
        }
    }
    dirs
}
