//! Follows one Codex agent as `follow` does Claude Code's: wakes when its rollout grows or the
//! agent list changes, and reports the same updates: the conversation, new entries, the turn in
//! progress, the approval on its screen and its queued follow-up inputs (read again when a
//! message is queued).

use std::path::{Path, PathBuf};

use futures::StreamExt;
use inotify::WatchMask;
use tokio::sync::mpsc;
use valerie_proto::{Ask, Event, Status, Working};

use super::rollout::Rollout;
use super::screen;
use crate::agents::follow::Update;
use crate::agents::list::Session;
use crate::agents::tmux;
use crate::agents::transcript::conversation;
use crate::AppState;

/// Updates until the agent exits or the receiver is dropped.
pub fn follow(state: &AppState, pid: u32) -> mpsc::Receiver<Update> {
    let (tx, rx) = mpsc::channel(16);
    let mut sessions = state.sessions.clone();
    tokio::spawn(async move {
        let Some(mut changes) = crate::notify::changes() else {
            return;
        };
        let mut follower = Follower::default();
        let mut queued = super::send::QUEUED.subscribe();
        loop {
            let Some(now) = sessions.borrow().iter().find(|s| s.pid == pid).cloned() else {
                return;
            };
            if let Some(dir) = now.rollout.as_deref().and_then(Path::parent) {
                let mask = WatchMask::MODIFY | WatchMask::CREATE;
                let _ = changes.watches().add(dir, mask);
            }
            for update in follower.step(&now).await {
                if tx.send(update).await.is_err() {
                    return;
                }
            }
            tokio::select! {
                _ = changes.next() => {}
                changed = sessions.changed() => if changed.is_err() { return },
                _ = queued.changed() => {}
                _ = tx.closed() => return,
            }
        }
    });
    rx
}

#[derive(Default)]
struct Follower {
    /// The rollout read so far (`None` before the first look).
    path: Option<Option<PathBuf>>,
    reader: Rollout,
    /// What the client was last told.
    working: Option<Working>,
    ask: Option<Ask>,
    queued: Vec<String>,
}

impl Follower {
    async fn step(&mut self, now: &Session) -> Vec<Update> {
        let path = now.rollout.clone();
        let len = path
            .as_deref()
            .and_then(|p| std::fs::metadata(p).ok())
            .map_or(0, |m| m.len());
        let mut out = Vec::new();
        if self.path.as_ref() != Some(&path) || len < self.reader.offset {
            self.reader = Rollout::default();
            let mut entries = Vec::new();
            if let Some(p) = path.as_deref() {
                self.reader.read_on(p, |e| entries.push(e));
            }
            self.path = Some(path);
            (self.working, self.ask, self.queued) = (None, None, Vec::new());
            out.push(Update::Reset(conversation(entries)));
        } else if let Some(p) = path.as_deref().filter(|_| len > self.reader.offset) {
            let mut entries = Vec::new();
            self.reader.read_on(p, |e| entries.push(e));
            if !entries.is_empty() {
                out.push(Update::Entries(entries));
            }
        }
        let events = self.status(now).await;
        if !events.is_empty() {
            out.push(Update::Events(events));
        }
        out
    }

    /// The turn in progress, and what its pane shows while it works: an approval, the queue.
    async fn status(&mut self, now: &Session) -> Vec<Event> {
        let mut events = Vec::new();
        let working = self.reader.busy_since().map(|since_ms| Working {
            since_ms,
            tokens: self.reader.tokens(),
        });
        if working != self.working {
            self.working = working;
            events.push(Event::Working(working));
        }
        let shown = match (working.is_some(), now.pane()) {
            (true, Some(pane)) => tmux::screen(now, pane).await.unwrap_or_default(),
            _ => String::new(),
        };
        let waiting = now.agent().status == Status::Waiting;
        let ask = waiting.then(|| screen::asked(&shown)).flatten();
        if ask != self.ask {
            self.ask.clone_from(&ask);
            events.push(Event::Ask(ask));
        }
        let queued = screen::queued(&shown);
        if queued != self.queued {
            self.queued.clone_from(&queued);
            events.push(Event::Queued(queued));
        }
        events
    }
}
