//! The status feature (`GET /status`, `POST /seen`, `POST /unseen`): the usage limits, each
//! agent's context fill and last finish with when the user last opened it (or marked it unread).
//! Event-driven: context fills are re-read when a transcript changes (`fill`). The desktop reads its own machine's vital signs.

pub mod context;
pub mod fill;
pub mod limits;
pub mod marks;
pub mod subs;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::State;
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use tokio::sync::watch;
use valerie_proto::status::{Meter, Report, Seen, Usage};
use valerie_proto::{routes as r, Event};

use crate::agents::list::{Session, Sessions};

struct Hub {
    /// This machine's name, the `host` of its agents.
    name: String,
    projects: PathBuf,
    sessions: Sessions,
    usage: watch::Receiver<Option<Usage>>,
    /// When the user last opened each agent (pid → ms since the epoch).
    seen: watch::Sender<HashMap<u32, u64>>,
}

/// The status routes, and the seen marks they keep (what `/wait` tells the phone of finishes).
pub fn routes<S: Clone + Send + Sync + 'static>(
    claude_dir: PathBuf,
    name: String,
    sessions: Sessions,
) -> (Router<S>, watch::Receiver<marks::Marks>) {
    let home = claude_dir.parent().map(PathBuf::from).unwrap_or_default();
    let cache = home.join(".cache");
    let saved = marks::file(&home);
    let (seen, _) = watch::channel(marks::load(&saved));
    tokio::spawn(marks::keep(seen.subscribe(), saved));
    let marks = seen.subscribe();
    let hub = Arc::new(Hub {
        name,
        projects: claude_dir.join("projects"),
        usage: limits::watch(cache),
        sessions,
        seen,
    });
    tokio::spawn(first_sight(hub.clone()));
    let routes = Router::new()
        .route(r::STATUS, get(stream))
        .route(r::SEEN, post(mark_seen))
        .route(r::UNSEEN, post(mark_unseen))
        .with_state(hub);
    (routes, marks)
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Keeps the marks in step with the agent list (`marks::sight`).
async fn first_sight(hub: Arc<Hub>) {
    let mut sessions = hub.sessions.clone();
    let alive = |pid: u32| std::path::Path::new(&format!("/proc/{pid}")).exists();
    loop {
        let list = sessions.borrow_and_update().clone();
        hub.seen
            .send_if_modified(|seen| marks::sight(seen, &list, alive));
        if sessions.changed().await.is_err() {
            return;
        }
    }
}

async fn mark_seen(State(hub): State<Arc<Hub>>, Json(seen): Json<Seen>) -> StatusCode {
    mark(&hub, &seen, now_ms())
}

/// `POST /unseen`: its last finish is unread again, until the user opens it (the old hub's
/// "back to unread"; a later finish is news anyway).
async fn mark_unseen(State(hub): State<Arc<Hub>>, Json(seen): Json<Seen>) -> StatusCode {
    mark(&hub, &seen, 0)
}

/// The agent's seen mark set to `at` (ms since the epoch); 404 for another machine's agent.
fn mark(hub: &Hub, seen: &Seen, at: u64) -> StatusCode {
    if seen.host != hub.name {
        return StatusCode::NOT_FOUND;
    }
    hub.seen.send_modify(|marks| {
        marks.insert(seen.pid, at);
    });
    StatusCode::NO_CONTENT
}

/// When the agent last finished (ms since the epoch), 0 while it works (a background shell
/// still running counts) or asks; 1 when idle with no time known.
pub fn done_at(s: &Session) -> u64 {
    if s.agent().status == valerie_proto::Status::Idle {
        s.status_updated_at.max(1)
    } else {
        0
    }
}

fn meter(hub: &Hub, s: &Session, fills: &fill::Fills, seen: &HashMap<u32, u64>) -> Meter {
    let (context, window) = fills.get(s.pid);
    Meter {
        host: hub.name.clone(),
        pid: s.pid,
        context,
        window,
        done_at: done_at(s),
        seen_at: seen.get(&s.pid).copied().unwrap_or(0),
        since: s.status_updated_at,
        active_at: fills.written(s.pid),
        subs: fills.subs(s.pid),
    }
}

/// `GET /status`: the report on connect and whenever it changes.
async fn stream(State(hub): State<Arc<Hub>>) -> impl IntoResponse {
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        let (mut sessions, mut usage) = (hub.sessions.clone(), hub.usage.clone());
        let mut seen = hub.seen.subscribe();
        let mut last: Option<Report> = None;
        let mut fills = fill::Fills::new(hub.projects.clone());
        fills.track(&sessions.borrow_and_update());
        loop {
            let marks = seen.borrow_and_update().clone();
            let list = sessions.borrow().clone();
            let report = Report {
                usage: *usage.borrow_and_update(),
                meters: list
                    .iter()
                    .map(|s| meter(&hub, s, &fills, &marks))
                    .collect(),
            };
            if last.as_ref() != Some(&report) {
                last = Some(report.clone());
                if tx.send(Event::Status(report)).is_err() {
                    return;
                }
            }
            tokio::select! {
                Ok(()) = sessions.changed() => fills.track(&sessions.borrow_and_update()),
                () = fills.changed() => {}
                Ok(()) = usage.changed() => {}
                Ok(()) = seen.changed() => {}
                _ = tx.closed() => return,
            }
        }
    });
    crate::sse(events(rx))
}

fn events(rx: tokio::sync::mpsc::UnboundedReceiver<Event>) -> impl futures::Stream<Item = Event> {
    futures::stream::unfold(rx, |mut rx| async move { rx.recv().await.map(|e| (e, rx)) })
}
