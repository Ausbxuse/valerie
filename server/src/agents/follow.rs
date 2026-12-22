//! Follows one agent: wakes when its transcript, its subagents or the session list change, and
//! reports what changed: new transcript entries, subagent steps, the question on its screen,
//! the turn in progress. A new session id (after /clear) or a rewind starts over.

use std::path::{Path, PathBuf};

use futures::StreamExt;
use inotify::WatchMask;
use tokio::sync::mpsc;
use valerie_proto::launch::Runtime;
use valerie_proto::{Ask, Event, Message, Status, Working};

use super::answer::asked;
use super::list::Session;
use super::screen_walk;
use super::subagents::Subagents;
use super::transcript::{Entry, Tail};
use crate::AppState;

pub enum Update {
    /// The conversation (its recent part, `recent`), on start and when the transcript starts over.
    Reset(Vec<Message>),
    Entries(Vec<Entry>),
    /// News from beyond the transcript's lines: subagents, the question, the turn, the queue.
    Events(Vec<Event>),
}

/// Updates until the agent exits or the receiver is dropped.
pub fn follow(state: &AppState, pid: u32) -> mpsc::Receiver<Update> {
    let codex = state
        .sessions
        .borrow()
        .iter()
        .any(|s| s.pid == pid && s.runtime == Runtime::Codex);
    if codex {
        return super::codex::follow::follow(state, pid);
    }
    let (tx, rx) = mpsc::channel(16);
    let mut sessions = state.sessions.clone();
    let projects = state.config.claude_dir.join("projects");
    tokio::spawn(async move {
        let Some(mut changes) = crate::notify::changes() else {
            return;
        };
        let watches = changes.watches();
        let mut follower = Follower::new(projects.clone());
        loop {
            let Some(now) = sessions.borrow().iter().find(|s| s.pid == pid).cloned() else {
                return;
            };
            let path = transcript(&projects, &now);
            let any = WatchMask::MODIFY | WatchMask::CREATE | WatchMask::MOVED_TO;
            let subagents = path.with_extension("").join("subagents");
            let _ = watches.clone().add(&projects, WatchMask::CREATE);
            for (dir, mask) in [
                (path.parent().unwrap_or(&projects).to_path_buf(), any),
                (path.with_extension(""), WatchMask::CREATE),
                (subagents, any | WatchMask::CLOSE_WRITE),
            ] {
                let _ = watches.clone().add(dir, mask);
            }
            for update in follower.step(&now, &path).await {
                if tx.send(update).await.is_err() {
                    return;
                }
            }
            tokio::select! {
                _ = changes.next() => {}
                changed = sessions.changed() => if changed.is_err() { return },
                _ = tx.closed() => return,
            }
        }
    });
    rx
}

struct Follower {
    session: String,
    tail: Tail,
    subagents: Subagents,
    /// What the client was last told; `status` is `None` until the first look.
    status: Option<Status>,
    ask: Option<Ask>,
    working: Option<Working>,
    /// Its turn ended with a background shell running and it hasn't stopped working since: its
    /// turn's start is kept.
    shelled: bool,
    /// No transcript: the conversation last read off the pane.
    walked: Vec<Message>,
}

impl Follower {
    fn new(projects: PathBuf) -> Follower {
        Follower {
            session: String::new(),
            tail: Tail::default(),
            subagents: Subagents::new(&projects),
            status: None,
            ask: None,
            working: None,
            shelled: false,
            walked: Vec::new(),
        }
    }

    async fn step(&mut self, now: &Session, path: &Path) -> Vec<Update> {
        if !path.exists() {
            return self.walk(now).await;
        }
        let len = std::fs::metadata(path).map_or(0, |m| m.len());
        let mut out = Vec::new();
        let mut events = Vec::new();
        let restart = now.session_id != self.session || len < self.tail.offset;
        let new = match restart {
            true => Vec::new(),
            false => self.tail.feed(&read_from(path, self.tail.offset)),
        };
        let changed = if restart || self.tail.forked() {
            if restart {
                self.session = now.session_id.clone();
                self.subagents = Subagents::new(path);
                (self.status, self.ask, self.working) = (None, None, None);
            }
            out.push(self.rebuild(path, &mut events));
            true
        } else {
            let changed = !new.is_empty();
            if changed {
                out.push(Update::Entries(new));
            }
            events.extend(self.subagents.read());
            changed
        };
        events.extend(self.status(now, changed).await);
        if !events.is_empty() {
            out.push(Update::Events(events));
        }
        out
    }

    /// The conversation again (its active branch), on start, a new session or a rewind.
    fn rebuild(&mut self, path: &Path, events: &mut Vec<Event>) -> Update {
        let (tail, mut messages) = super::recent::read(path, super::recent::SPAN);
        self.tail = tail;
        self.subagents.fill(&mut messages);
        let queued = self.tail.queued();
        if !queued.is_empty() {
            events.push(Event::Queued(queued));
        }
        Update::Reset(messages)
    }

    /// No transcript to follow: the conversation read off the agent's pane (iter-864's screen
    /// walk), sent when it changed, at each change of the agent's state.
    async fn walk(&mut self, now: &Session) -> Vec<Update> {
        let first = self.status.is_none();
        let screen = match now.pane() {
            Some(pane) => super::tmux::screen(now, pane).await,
            None => None,
        };
        let walked = screen.map_or_else(Vec::new, |s| screen_walk::conversation(&s));
        let mut out = Vec::new();
        if first || walked != self.walked {
            self.walked.clone_from(&walked);
            out.push(Update::Reset(walked));
        }
        let events = self.status(now, false).await;
        if !events.is_empty() {
            out.push(Update::Events(events));
        }
        out
    }

    /// The turn in progress and the question on screen, when they changed. The screen is read
    /// when the agent starts waiting, and again when its transcript grows while it waits.
    async fn status(&mut self, now: &Session, changed: bool) -> Vec<Event> {
        let status = now.agent().status;
        let mut events = Vec::new();
        // held by shells, its words stay put: a shell's end taken as a turn moves neither
        let held = self.working.filter(|_| self.shelled);
        let working = (status != Status::Idle).then(|| Working {
            since_ms: since(now, self.working, self.shelled),
            tokens: held.map_or_else(|| self.tail.turns().tokens(), |w| w.tokens),
        });
        // from a turn that ended with a shell running until it stops working
        self.shelled = working.is_some() && (self.shelled || now.turn() == Status::Idle);
        if working != self.working {
            self.working = working;
            events.push(Event::Working(working));
        }
        let waiting = status == Status::Waiting;
        let started = self.status != Some(Status::Waiting);
        self.status = Some(status);
        let ask = match (waiting, started || changed) {
            (false, _) => None,
            (true, true) => asked(now, started).await,
            (true, false) => self.ask.clone(),
        };
        // since the call it waits on was written (else since it began waiting), kept while it waits
        let at = self.ask.as_ref().filter(|_| !started).map(|a| a.since_ms);
        let at = at
            .or(self.tail.turns().at_ms())
            .unwrap_or(now.status_updated_at);
        let ask = ask.map(|a| Ask { since_ms: at, ..a });
        if ask != self.ask {
            self.ask.clone_from(&ask);
            events.push(Event::Ask(ask));
        }
        events
    }
}

/// When the agent last turned busy: `statusUpdatedAt` while it is busy (the file stamps each
/// status change); a question, or a turn ended with a background shell running, keeps the
/// turn's start (until the answer makes it busy again). A shell's end taken as a turn of its own
/// (`shelled`: it never stopped working) keeps it too: "Working · 4m" never drops to "Working".
fn since(now: &Session, was: Option<Working>, shelled: bool) -> u64 {
    match (now.turn(), was) {
        (Status::Waiting | Status::Idle, Some(w)) => w.since_ms,
        (Status::Busy, Some(w)) if shelled => w.since_ms,
        _ => now.status_updated_at,
    }
}

/// `projects/<cwd with every non-alphanumeric as '-'>/<session>.jsonl`, or wherever a file of
/// that session already is.
pub fn transcript(projects: &Path, session: &Session) -> PathBuf {
    let file = format!("{}.jsonl", session.session_id);
    let dir: String = session
        .cwd
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '-' })
        .collect();
    let expected = projects.join(dir).join(&file);
    if expected.exists() {
        return expected;
    }
    let found = std::fs::read_dir(projects).ok().and_then(|dirs| {
        dirs.flatten()
            .map(|d| d.path().join(&file))
            .find(|p| p.exists())
    });
    found.unwrap_or(expected)
}

/// The file's bytes from `offset` on; none when it can't be read.
pub fn read_from(path: &Path, offset: u64) -> Vec<u8> {
    use std::io::{Read, Seek, SeekFrom};
    let mut bytes = Vec::new();
    if let Ok(mut file) = std::fs::File::open(path) {
        if file.seek(SeekFrom::Start(offset)).is_ok() {
            let _ = file.read_to_end(&mut bytes);
        }
    }
    bytes
}

/// The file from `offset` on, read as it is asked for: a long session's log is gigabytes.
pub fn open_at(path: &Path, offset: u64) -> Option<std::io::BufReader<std::fs::File>> {
    use std::io::{Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    file.seek(SeekFrom::Start(offset)).ok()?;
    Some(std::io::BufReader::with_capacity(1 << 16, file))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn since_is_when_it_last_turned_busy() {
        let turn = |since_ms| {
            Some(Working {
                since_ms,
                tokens: 0,
            })
        };
        let cases = [
            ("busy", 100, None, 100),
            ("waiting", 100, None, 100),
            ("waiting", 300, turn(100), 100),
            ("busy", 3000, turn(100), 3000),
            ("busy", 100, turn(100), 100),
            // the turn ended with a shell running: still its turn's time
            ("idle", 3000, turn(100), 100),
        ];
        for (status, updated_at, was, want) in cases {
            let json = format!(
                r#"{{"pid":1,"cwd":"/","status":"{status}","statusUpdatedAt":{updated_at}}}"#
            );
            let now: Session = serde_json::from_str(&json).unwrap();
            assert_eq!(since(&now, was, false), want, "{status} {updated_at}");
            // busy again after a turn that ended with a shell running (its end's notification)
            let shelled = since(&now, was, true);
            assert_eq!(
                shelled,
                was.map_or(want, |w| w.since_ms),
                "{status} shelled"
            );
        }
    }
}
