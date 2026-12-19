//! Every agent's context fill and running subagents, kept current for one `/status` stream: read
//! when the agent is listed and again whenever inotify says its transcript, or a subagent's, was
//! written (no timer).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use futures::StreamExt;
use inotify::{WatchDescriptor, WatchMask};

use super::{context, subs};
use crate::agents::follow::transcript;
use crate::agents::list::Session;
use crate::notify::{self, Changes};
use valerie_proto::status::Subs;

/// What a transcript without usage yet counts as: nothing of a 200k window.
pub const EMPTY: (u64, u64) = (0, 200_000);

pub struct Fills {
    projects: PathBuf,
    changes: Option<Changes>,
    /// Each watched folder, by its watch.
    dirs: HashMap<WatchDescriptor, PathBuf>,
    /// Each followed transcript's agent.
    files: HashMap<PathBuf, u32>,
    /// Each agent's (tokens, window).
    fills: HashMap<u32, (u64, u64)>,
    /// Each agent's session folder and its subagents' folder, to the agent.
    owners: HashMap<PathBuf, (u32, PathBuf)>,
    /// Each agent's running subagents.
    subs: HashMap<u32, Subs>,
    /// When each agent's transcript was last written, in ms since the Unix epoch, to the minute
    /// (a report a minute at most for an agent at work).
    written: HashMap<u32, u64>,
}

impl Fills {
    pub fn new(projects: PathBuf) -> Fills {
        Fills {
            projects,
            changes: None,
            dirs: HashMap::new(),
            files: HashMap::new(),
            fills: HashMap::new(),
            owners: HashMap::new(),
            subs: HashMap::new(),
            written: HashMap::new(),
        }
    }

    /// Follows these agents' transcripts (and no others), each read now.
    pub fn track(&mut self, list: &[Session]) {
        self.changes = notify::changes();
        self.dirs.clear();
        self.files.clear();
        self.fills.clear();
        self.owners.clear();
        self.subs.clear();
        self.written.clear();
        let mask = WatchMask::MODIFY | WatchMask::CREATE | WatchMask::MOVED_TO;
        for s in list {
            let path = transcript(&self.projects, s);
            let dir = path.parent().unwrap_or(&self.projects).to_path_buf();
            if let Some(wd) = self
                .changes
                .as_ref()
                .and_then(|c| c.watches().add(&dir, mask).ok())
            {
                self.dirs.insert(wd, dir);
            }
            self.fills.insert(s.pid, read(&path));
            let at = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
            self.written.insert(s.pid, at.map_or(0, minute));
            let session = path.with_extension("");
            for owned in [session.clone(), subs::dir(&path)] {
                self.owners.insert(owned.clone(), (s.pid, path.clone()));
                self.watch(&owned);
            }
            self.reread_subs(s.pid, &path);
            self.files.insert(path, s.pid);
        }
    }

    /// Watches `dir` when it exists (a session or subagents folder made later is watched then).
    fn watch(&mut self, dir: &Path) {
        let mask = WatchMask::MODIFY | WatchMask::CREATE | WatchMask::MOVED_TO;
        let watches = self.changes.as_ref().map(|c| c.watches());
        if let Some(wd) = watches.and_then(|mut w| w.add(dir, mask).ok()) {
            self.dirs.insert(wd, dir.to_path_buf());
        }
    }

    fn reread_subs(&mut self, pid: u32, transcript: &Path) {
        match subs::read(transcript, crate::started::started(pid)) {
            Some(running) => self.subs.insert(pid, running),
            None => self.subs.remove(&pid),
        };
    }

    /// Agent `pid`'s running subagents.
    pub fn subs(&self, pid: u32) -> Option<Subs> {
        self.subs.get(&pid).cloned()
    }

    /// A write in a session's or subagents' folder: a folder made there is watched, and its
    /// agent's subagents re-read; false when no agent owns it.
    fn subagent_news(&mut self, dir: &Path, path: &Path) -> bool {
        if let Some((pid, transcript)) = self.owners.get(path).cloned() {
            self.watch(path);
            self.reread_subs(pid, &transcript);
            return true;
        }
        let Some((pid, transcript)) = self.owners.get(dir).cloned() else {
            return false;
        };
        self.reread_subs(pid, &transcript);
        true
    }

    /// When agent `pid`'s transcript was last written (to the minute); 0 when unknown.
    pub fn written(&self, pid: u32) -> u64 {
        self.written.get(&pid).copied().unwrap_or(0)
    }

    pub fn get(&self, pid: u32) -> (u64, u64) {
        self.fills.get(&pid).copied().unwrap_or(EMPTY)
    }

    /// Resolves once a followed transcript was written and re-read; never without a watch.
    pub async fn changed(&mut self) {
        while let Some(changes) = self.changes.as_mut() {
            let Some(Ok(event)) = changes.next().await else {
                break;
            };
            let Some(dir) = self.dirs.get(&event.wd).cloned() else {
                continue;
            };
            let Some(path) = event.name.map(|n| dir.join(n)) else {
                continue;
            };
            if let Some((path, &pid)) = self.files.get_key_value(&path) {
                self.fills.insert(pid, read(path));
                self.written
                    .insert(pid, minute(std::time::SystemTime::now()));
                return;
            }
            if self.subagent_news(&dir, &path) {
                return;
            }
        }
        self.changes = None;
        std::future::pending().await
    }
}

/// `at` in ms since the Unix epoch, down to its minute.
fn minute(at: std::time::SystemTime) -> u64 {
    let ms = at
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    ms - ms % 60_000
}

fn read(path: &Path) -> (u64, u64) {
    context::read(path).unwrap_or(EMPTY)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_transcript_write_updates_its_agents_fill() {
        let projects = std::env::temp_dir().join(format!("valerie-fill-{}", std::process::id()));
        let dir = projects.join("-p-x");
        std::fs::create_dir_all(&dir).unwrap();
        let s = Session {
            pid: 7,
            session_id: "s1".into(),
            cwd: "/p/x".into(),
            name: String::new(),
            status: "busy".into(),
            status_updated_at: 0,
            tmux: String::new(),
            socket: String::new(),
            last: Vec::new(),
            shells: 0,
            runtime: Default::default(),
            rollout: None,
        };
        let mut fills = Fills::new(projects.clone());
        fills.track(std::slice::from_ref(&s));
        assert_eq!(fills.get(7), EMPTY);
        assert_eq!(fills.written(7), 0);
        let line = r#"{"message":{"model":"m","usage":{"input_tokens":1234}}}"#;
        std::fs::write(dir.join("s1.jsonl"), format!("{line}\n")).unwrap();
        let woke = tokio::time::timeout(std::time::Duration::from_secs(5), fills.changed());
        assert!(woke.await.is_ok());
        assert_eq!(fills.get(7), (1234, 200_000));
        // (Written now: its minute.)
        let now = minute(std::time::SystemTime::now());
        assert!(fills.written(7).is_multiple_of(60_000) && now - fills.written(7) <= 60_000);
        std::fs::remove_dir_all(&projects).unwrap();
    }
}
