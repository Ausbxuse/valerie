//! The live Codex agents, kept current: their processes and rollouts are found again when a
//! rollout appears or an agent exits, each rollout is read on as it grows (busy or idle, its
//! last messages), and a busy agent's pane is looked at once its rollout goes quiet, when an
//! approval prompt would be waiting.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use inotify::{EventMask, WatchMask};
use tokio::sync::watch;
use tokio::time::Instant;
use valerie_proto::Message;

use super::find::{self, Head};
use super::rollout::Rollout;
use super::scan;
use crate::agents::follow::read_from;
use crate::agents::list::{any_exit, Session, Sessions};
use crate::agents::transcript::Entry;
use crate::agents::{glance, tmux};

/// How long a busy agent's rollout stays unwritten before its pane is looked at.
const QUIET: Duration = Duration::from_millis(1500);
/// Messages kept per agent for its card.
const RECENT: usize = 50;

/// One agent and what its rollout said so far.
struct Live {
    session: Session,
    reader: Rollout,
    recent: VecDeque<Message>,
    /// Its pane showed an approval prompt since the rollout last grew.
    waiting: bool,
}

/// Starts the watcher over `home`'s rollouts for agents on `scope`'s tmux server.
pub fn start(home: PathBuf, scope: Option<String>) -> Sessions {
    let mut world = World::new(home, scope);
    world.rescan();
    let (tx, rx) = watch::channel(world.sessions());
    let Some(mut changes) = crate::notify::changes() else {
        // No inotify: the list stays as first read, its sender kept so the list never sees it end.
        tokio::spawn(async move { tx.closed().await });
        return rx;
    };
    tokio::spawn(async move {
        if !world.home.is_dir() {
            tokio::select! {
                Some(()) = crate::notify::directory(&world.home) => (),
                _ = tx.closed() => return,
            }
            world.watch(&changes);
            world.rescan();
            tx.send_replace(world.sessions());
        }
        // Agents already at work get their first look too.
        let mut quiet = world.read_on().then(|| Instant::now() + QUIET);
        loop {
            world.watch(&changes);
            let pids: Vec<u32> = world.live.iter().map(|l| l.session.pid).collect();
            let wake = quiet.unwrap_or_else(|| Instant::now() + Duration::from_secs(86400));
            tokio::select! {
                event = changes.next() => {
                    let created = event.and_then(Result::ok).is_some_and(|e| {
                        e.mask.intersects(EventMask::CREATE | EventMask::MOVED_TO | EventMask::ISDIR)
                    });
                    if created { world.rescan() }
                    if world.read_on() { quiet = Some(Instant::now() + QUIET) }
                }
                _ = any_exit(&pids) => {
                    world.rescan();
                    if world.read_on() { quiet = Some(Instant::now() + QUIET) }
                }
                _ = tokio::time::sleep_until(wake), if quiet.is_some() => {
                    quiet = None;
                    world.look().await;
                }
                _ = tx.closed() => return,
            }
            let now = world.sessions();
            tx.send_if_modified(|list| (*list != now).then(|| *list = now).is_some());
        }
    });
    rx
}

struct World {
    home: PathBuf,
    scope: Option<String>,
    heads: HashMap<PathBuf, Head>,
    live: Vec<Live>,
}

impl World {
    fn new(home: PathBuf, scope: Option<String>) -> World {
        World {
            home,
            scope,
            heads: HashMap::new(),
            live: Vec::new(),
        }
    }

    fn sessions_dir(&self) -> PathBuf {
        self.home.join("sessions")
    }

    /// Finds the agents and their rollouts again; an agent on the same rollout reads on.
    fn rescan(&mut self) {
        self.heads = scan::heads(&self.sessions_dir(), std::mem::take(&mut self.heads));
        let names = scan::names(&self.home);
        let procs = find::procs(self.scope.as_deref());
        let mut old = std::mem::take(&mut self.live);
        for mut session in find::sessions(&procs, &self.heads) {
            session.name = names
                .get(&session.session_id)
                .cloned()
                .unwrap_or_else(|| folder_name(&session.cwd));
            let kept = old
                .iter()
                .position(|l| l.session.pid == session.pid && l.session.rollout == session.rollout);
            let live = match kept {
                Some(i) => Live {
                    session,
                    ..old.swap_remove(i)
                },
                None => Live::new(session),
            };
            self.live.push(live);
        }
        self.read_on();
    }

    /// Reads each rollout's new lines; whether an agent is busy (its pane worth a look later).
    fn read_on(&mut self) -> bool {
        self.live.iter_mut().for_each(Live::read_on);
        self.live.iter().any(|l| l.reader.busy_since().is_some())
    }

    /// Looks at each busy agent's pane for an approval prompt.
    async fn look(&mut self) {
        for live in self.live.iter_mut() {
            let Some(pane) = live.session.pane().map(str::to_owned) else {
                continue;
            };
            if live.reader.busy_since().is_some() && !live.waiting {
                let screen = tmux::screen(&live.session, &pane).await;
                live.waiting = screen.is_some_and(|s| super::screen::asked(&s).is_some());
            }
        }
    }

    /// Watches every rollout folder for new files, and the live ones' folders for writes too.
    fn watch(&self, changes: &crate::notify::Changes) {
        let watches = changes.watches();
        let dirs = scan::dirs(&self.sessions_dir());
        let _ = watches.clone().add(&self.home, WatchMask::CREATE);
        for dir in dirs {
            let live = self.live.iter().any(|l| {
                l.session.rollout.as_deref().and_then(Path::parent) == Some(dir.as_path())
            });
            let mut mask = WatchMask::CREATE | WatchMask::MOVED_TO;
            if live {
                mask |= WatchMask::MODIFY;
            }
            let _ = watches.clone().add(&dir, mask);
        }
    }

    fn sessions(&self) -> Vec<Session> {
        self.live.iter().map(Live::session).collect()
    }
}

impl Live {
    fn new(session: Session) -> Live {
        Live {
            session,
            reader: Rollout::default(),
            recent: VecDeque::new(),
            waiting: false,
        }
    }

    fn read_on(&mut self) {
        let Some(path) = self.session.rollout.clone() else {
            return;
        };
        let len = std::fs::metadata(&path).map_or(0, |m| m.len());
        if len < self.reader.offset {
            (self.reader, self.recent) = (Rollout::default(), VecDeque::new());
        }
        if len == self.reader.offset {
            return;
        }
        let bytes = read_from(&path, self.reader.offset);
        for entry in self.reader.feed(&bytes) {
            if let Entry::Said(message) = entry {
                self.recent.push_back(message);
                if self.recent.len() > RECENT {
                    self.recent.pop_front();
                }
            }
        }
        self.waiting = false;
    }

    /// The agent as the list shows it: busy, waiting on an approval, or idle.
    fn session(&self) -> Session {
        let since = self.reader.busy_since();
        let status = match (since, self.waiting) {
            (None, _) => "idle",
            (Some(_), false) => "busy",
            (Some(_), true) => "waiting",
        };
        Session {
            status: status.to_owned(),
            status_updated_at: since.unwrap_or(0),
            last: glance::card(self.recent.iter().cloned().collect()),
            ..self.session.clone()
        }
    }
}

/// A folder's last part: what an agent without a thread name is called.
fn folder_name(cwd: &str) -> String {
    cwd.rsplit('/').next().unwrap_or(cwd).to_owned()
}
