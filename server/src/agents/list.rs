//! The running agents: Claude Code's `~/.claude/sessions/<pid>.json`, re-read whenever that
//! folder changes or an agent's process exits (a killed agent leaves its file behind); their tmux
//! windows' names and order looked at again every `TMUX_LOOK` (tmux says nothing when a window is
//! swapped or renumbered) and at once after the app moves one (`tmux_changed`).

use std::os::fd::{FromRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

use axum::extract::State;
use axum::response::IntoResponse;
use futures::future::{select_all, BoxFuture, FutureExt};
use futures::StreamExt;
use inotify::WatchMask;
use serde::Deserialize;
use tokio::io::unix::AsyncFd;
use tokio::sync::{watch, Notify};
use valerie_proto::launch::Runtime;
use valerie_proto::{Agent, Message, Status};

use super::shells::Shells;
use crate::{AppState, Config};

/// How often the agents' tmux windows are read again: one `list-panes` per tmux server.
const TMUX_LOOK: Duration = Duration::from_secs(2);

/// Something here moved a tmux window: the order is read again now.
static TMUX_CHANGED: Notify = Notify::const_new();

/// Tells the watcher a tmux window moved (its next list follows at once).
pub fn tmux_changed() {
    TMUX_CHANGED.notify_one();
}

/// The live sessions, always current.
pub type Sessions = watch::Receiver<Vec<Session>>;

/// One agent's session file, plus the tmux server it runs in.
#[derive(Clone, Debug, PartialEq, Deserialize)]
pub struct Session {
    pub pid: u32,
    #[serde(rename = "sessionId", default)]
    pub session_id: String,
    pub cwd: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub status: String,
    /// When `status` last changed, in ms since the Unix epoch.
    #[serde(rename = "statusUpdatedAt", default)]
    pub status_updated_at: u64,
    /// "session:@window.%pane"
    #[serde(default)]
    pub tmux: String,
    /// The tmux server's socket, from the agent's `TMUX` variable.
    #[serde(skip)]
    pub socket: String,
    /// Its last messages (`glance`), read with the list.
    #[serde(skip)]
    pub last: Vec<Message>,
    /// Its background shells still running (`shells`), counted with the list.
    #[serde(skip)]
    pub shells: u32,
    /// Claude Code, or Codex (found by `codex::watch`, not by a session file).
    #[serde(skip)]
    pub runtime: Runtime,
    /// A Codex agent's rollout, once it has one; `None` for Claude Code.
    #[serde(skip)]
    pub rollout: Option<PathBuf>,
}

impl Session {
    /// Its state everywhere: Claude Code's own, and working while a background shell it started
    /// still runs after its turn ended (asking wins).
    pub fn agent(&self) -> Agent {
        let status = match self.turn() {
            Status::Idle if self.shells > 0 => Status::Busy,
            own => own,
        };
        Agent {
            host: String::new(),
            pid: self.pid,
            name: self.name.clone(),
            cwd: self.cwd.clone(),
            status,
            last: self.last.clone(),
        }
    }

    /// Claude Code's own state: a turn running, a question, or neither (shells aside).
    pub fn turn(&self) -> Status {
        match self.status.as_str() {
            "busy" => Status::Busy,
            "waiting" => Status::Waiting,
            _ => Status::Idle,
        }
    }

    pub fn pane(&self) -> Option<&str> {
        self.tmux.rsplit('.').next().filter(|p| p.starts_with('%'))
    }
}

/// `GET /agents`: the agent list now and after every change.
pub async fn stream(State(state): State<AppState>) -> impl IntoResponse {
    crate::sse(crate::hosts::merge::events(&state))
}

/// Starts the watcher; it stops when the last receiver is gone.
pub fn watch(config: &Config) -> Sessions {
    let dir = config.claude_dir.join("sessions");
    let scope = config.tmux_socket.clone();
    // Watch first, then read: an agent starting in between is caught either way.
    let mask = WatchMask::CREATE | WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::DELETE;
    let mut changes = crate::notify::folder(&dir, mask);
    let mut codex =
        super::codex::watch::start(super::codex::home(&config.claude_dir), scope.clone());
    let mut shells = Shells::default();
    let mut raw = read_all(&dir, scope.as_deref(), &mut shells);
    let (tx, rx) = watch::channel(with(&raw, &codex));
    tokio::spawn(async move {
        loop {
            let pids: Vec<u32> = tx.borrow().iter().map(|s| s.pid).collect();
            let files = tokio::select! {
                () = session_change(&dir, mask, &mut changes) => true,
                _ = any_exit(&pids) => true,
                _ = codex.changed() => true,
                () = shells.changed() => true,
                () = TMUX_CHANGED.notified() => false,
                () = tokio::time::sleep(TMUX_LOOK) => false,
                _ = tx.closed() => return,
            };
            if files {
                raw = read_all(&dir, scope.as_deref(), &mut shells);
            }
            let now = with(&raw, &codex);
            tx.send_if_modified(|list| (*list != now).then(|| *list = now).is_some());
        }
    });
    rx
}

/// A missing Claude directory must never end the Codex or tmux streams.
async fn session_change(dir: &Path, mask: WatchMask, changes: &mut Option<crate::notify::Changes>) {
    if let Some(stream) = changes {
        if let Some(Ok(event)) = stream.next().await {
            if !event.mask.contains(inotify::EventMask::IGNORED) {
                return;
            }
        }
        *changes = None;
    }
    crate::notify::directory(dir).await;
    *changes = crate::notify::folder(dir, mask);
    if changes.is_none() {
        futures::future::pending::<()>().await;
    }
}

/// Claude Code's sessions and the Codex agents, named after their tmux windows, in their order.
fn with(raw: &[Session], codex: &Sessions) -> Vec<Session> {
    let mut list = raw.to_vec();
    list.extend(codex.borrow().iter().cloned());
    super::windows::apply(&mut list);
    list
}

/// The live sessions in `scope`, sorted by name, each with its last messages and running shells.
fn read_all(dir: &Path, scope: Option<&str>, shells: &mut Shells) -> Vec<Session> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let projects = dir.parent().unwrap_or(dir).join("projects");
    let mut list: Vec<Session> = entries
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| serde_json::from_slice::<Session>(&std::fs::read(e.path()).ok()?).ok())
        .filter_map(|mut s| {
            s.socket = tmux_socket(s.pid)?;
            scope.is_none_or(|only| only == s.socket).then_some(s)
        })
        .map(|mut s| {
            s.last = super::glance::last(&projects, &s);
            s
        })
        .collect();
    list.sort_by(|a, b| a.name.cmp(&b.name));
    count_shells(&projects, &mut list, shells);
    list
}

/// Each session's running shells; the transcripts of those idle with one are watched for its end.
fn count_shells(projects: &Path, list: &mut [Session], shells: &mut Shells) {
    let mut listed = Vec::new();
    let mut idle = Vec::new();
    for s in list.iter_mut() {
        let path = super::follow::transcript(projects, s);
        // the transcript's open shells, as many as still run under the agent: one stopped
        // without its notification (KillShell, a restart) has no process left
        let open = shells.count(&path, crate::started::started(s.pid));
        s.shells = open.min(super::shells::alive(s.pid));
        if s.shells > 0 && s.turn() == Status::Idle {
            idle.push(path.clone());
        }
        listed.push(path);
    }
    shells.keep(&listed, idle);
}

/// The socket in the process's `TMUX` ("socket,pid,session"); `None` when it has exited.
fn tmux_socket(pid: u32) -> Option<String> {
    let environ = std::fs::read(format!("/proc/{pid}/environ")).ok()?;
    let tmux = environ
        .split(|&b| b == 0)
        .find_map(|var| var.strip_prefix(b"TMUX="));
    let socket = tmux.map(|t| t.split(|&b| b == b',').next().unwrap_or_default().to_vec());
    let socket = String::from_utf8_lossy(&socket.unwrap_or_default()).into_owned();
    Some(std::fs::canonicalize(&socket).map_or(socket, |p| p.display().to_string()))
}

/// Resolves when any of these processes exits; never, for none.
pub fn any_exit(pids: &[u32]) -> BoxFuture<'static, ()> {
    let exits: Vec<_> = pids.iter().filter_map(|&pid| exited(pid)).collect();
    if exits.is_empty() {
        return futures::future::pending().boxed();
    }
    select_all(exits).map(|_| ()).boxed()
}

fn exited(pid: u32) -> Option<BoxFuture<'static, ()>> {
    // SAFETY: pidfd_open takes a pid and flags and returns a new fd, or -1.
    let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) };
    if fd < 0 {
        return None;
    }
    // SAFETY: the fd was just opened and is owned by nothing else.
    let fd = AsyncFd::new(unsafe { OwnedFd::from_raw_fd(fd as i32) }).ok()?;
    Some(
        async move {
            let _ = fd.readable().await;
        }
        .boxed(),
    )
}
