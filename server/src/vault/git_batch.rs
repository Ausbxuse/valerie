//! A commit per batch per device: the vault's changes within BATCH of each other make one commit,
//! its author the device whose sync wrote them (in the 10 s after it began), else this machine.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::sync::broadcast::error::RecvError;
use tokio::time::{timeout_at, Instant};

use super::changes::{Batch, Feed};
use super::git::{tracked, Repo};
use super::{history, HOME};

/// Changes this close together make one commit.
const BATCH: Duration = Duration::from_secs(5);
/// What is seen changed this long after a device's sync began is its.
const WRITER_FOR: Duration = Duration::from_secs(10);

/// Devices whose sync just wrote to the vault, and when.
#[derive(Clone, Default)]
pub struct Writers(Arc<Mutex<Vec<(String, std::time::Instant)>>>);

impl Writers {
    pub fn wrote(&self, device: &str) {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        w.push((device.to_string(), std::time::Instant::now()));
    }

    fn fresh(&self) -> Vec<String> {
        let mut w = self.0.lock().unwrap_or_else(|e| e.into_inner());
        w.retain(|(_, at)| at.elapsed() < WRITER_FOR);
        let mut out: Vec<String> = Vec::new();
        for (d, _) in w.iter() {
            if !out.contains(d) {
                out.push(d.clone());
            }
        }
        out
    }
}

/// Changes seen and not yet committed: which, and who changed each.
#[derive(Default)]
pub struct Pending {
    paths: BTreeSet<String>,
    by_path: Vec<(String, String)>,
}

impl Pending {
    pub fn note(&mut self, paths: &[String], authors: &[String]) {
        for p in paths.iter().filter(|p| tracked(p)) {
            for a in authors {
                if !self.by_path.iter().any(|(x, y)| x == p && y == a) {
                    self.by_path.push((p.clone(), a.clone()));
                }
            }
            self.paths.insert(p.clone());
        }
    }
}

/// Commits what the vault at `root`'s feed tells, batch by batch, once the vault is under git:
/// its repository is made only when asked (`VALERIE_VAULT_GIT=1`), never quietly beside the
/// user's notes.
pub fn start(root: PathBuf, feed: &Feed, writers: Writers) {
    let asked = std::env::var_os("VALERIE_VAULT_GIT").is_some_and(|v| v == "1");
    if !asked && !Repo::place(&root).join("HEAD").exists() {
        return;
    }
    let mut rx = feed.batches.subscribe();
    tokio::spawn(async move {
        let me = crate::hosts::hostname();
        let (work, at, who) = (root.clone(), Repo::place(&root), me.clone());
        let repo = tokio::task::spawn_blocking(move || Repo::open(&work, &at, &who)).await;
        let repo = match repo {
            Ok(Ok(r)) => Arc::new(r),
            Ok(Err(e)) => return eprintln!("valerie-server: the vault isn't under git: {e}"),
            Err(_) => return,
        };
        let note = |pending: &mut Pending, b: &Batch| {
            let fresh = writers.fresh();
            let authors = if fresh.is_empty() {
                vec![me.clone()]
            } else {
                fresh
            };
            pending.note(&b.paths, &authors);
        };
        loop {
            let mut pending = Pending::default();
            match rx.recv().await {
                Ok(b) => note(&mut pending, &b),
                Err(RecvError::Lagged(_)) => continue,
                Err(RecvError::Closed) => return,
            }
            let until = Instant::now() + BATCH;
            while let Ok(got) = timeout_at(until, rx.recv()).await {
                match got {
                    Ok(b) => note(&mut pending, &b),
                    Err(RecvError::Lagged(_)) => continue,
                    Err(RecvError::Closed) => break,
                }
            }
            let repo = repo.clone();
            let _ = tokio::task::spawn_blocking(move || flush(&repo, pending)).await;
        }
    });
}

/// Commits the batch's paths still uncommitted, as their first author.
pub fn flush(repo: &Repo, mut batch: Pending) -> Result<Option<String>, String> {
    let open = repo.uncommitted(&batch.paths);
    batch.paths.retain(|p| open.contains(p));
    if batch.paths.is_empty() {
        return Ok(None);
    }
    let mut authors: Vec<&str> = Vec::new();
    for (p, a) in &batch.by_path {
        if batch.paths.contains(p) && !authors.contains(&a.as_str()) {
            authors.push(a);
        }
    }
    let author = authors.first().copied().unwrap_or(&repo.me);
    let mut message = if batch.paths.contains(HOME) {
        let now = std::fs::read_to_string(repo.work.join(HOME)).unwrap_or_default();
        format!("Home.md: {}", history::summary(&repo.at_head(HOME), &now))
    } else {
        summary(&batch.paths)
    };
    if authors.len() > 1 {
        message += &format!("\n\nWith {}", authors[1..].join(", "));
    }
    let done = repo.commit(author, &message);
    if let Err(e) = &done {
        eprintln!(
            "valerie-server: couldn't commit {}: {e}",
            summary(&batch.paths)
        );
    }
    done
}

/// "Home.md, Notes/A.md and 3 more"
fn summary(paths: &BTreeSet<String>) -> String {
    let shown: Vec<&str> = paths.iter().take(4).map(|s| s.as_str()).collect();
    match paths.len().saturating_sub(shown.len()) {
        0 => shown.join(", "),
        more => format!("{} and {more} more", shown.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_batch_is_one_commit_by_the_device_that_wrote_it() {
        let base = std::env::temp_dir().join(format!("valerie-git-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let work = base.join("vault");
        std::fs::create_dir_all(work.join("Notes")).unwrap();
        std::fs::write(work.join("Home.md"), "- [ ] Tea\n").unwrap();
        let repo = Repo::open(&work, &Repo::place(&work), "hub1").unwrap();
        assert_eq!(repo.log(5), [("hub1".into(), "The vault as it was".into())]);
        std::fs::write(work.join("Home.md"), "- [x] Tea\n").unwrap();
        std::fs::write(work.join("Notes/A.md"), "a").unwrap();
        std::fs::write(work.join("Notes/p.png"), "png").unwrap();
        let mut p = Pending::default();
        let paths = ["Home.md", "Notes/A.md", "Notes/p.png", ".valkrie/x.md"].map(String::from);
        p.note(&paths, &["fold8".into()]);
        assert!(flush(&repo, p).unwrap().is_some());
        assert_eq!(
            repo.log(1),
            [("fold8".into(), "Home.md: ticked \"Tea\"".into())]
        );
        let mut again = Pending::default();
        again.note(&["Notes/A.md".into()], &["desk".into()]);
        assert_eq!(flush(&repo, again), Ok(None));
        std::fs::remove_dir_all(&base).ok();
    }
}
