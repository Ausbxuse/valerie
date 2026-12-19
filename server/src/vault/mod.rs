//! The vault feature: Home.md's todos, live (`GET /todos`), changed line by line
//! (`POST /todos/op`), with its kept versions and their restore; the notes linking to a note
//! (`GET /vault/backlinks`); sync with devices, the trash, the stamp and `/events`,
//! the notes under git, and Syncthing's state.

pub mod changes;
mod events;
pub mod file;
pub mod git;
pub mod git_batch;
pub mod history;
pub mod index;
#[cfg(test)]
mod index_tests;
pub mod links;
pub mod model;
#[cfg(test)]
mod model_tests;
pub mod sync;
mod sync_routes;
mod syncthing;
pub mod times;
pub mod trash;
pub mod watch;
pub mod words;
#[cfg(test)]
mod words_tests;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use tokio::sync::{mpsc, watch as latest};
use valerie_proto::vault::{Restore, TodoLine, TodoOp};
use valerie_proto::{routes as r, Event};

use model::Refused;

pub const HOME: &str = "Home.md";
pub const TIMES: &str = "Home.times";
/// Versions `GET /todos/history` lists.
const VERSIONS: usize = 30;

struct Vault {
    root: PathBuf,
    /// Held while a change reads and writes Home.md.
    lock: Mutex<()>,
    todos: latest::Receiver<Vec<TodoLine>>,
    links: Arc<index::Index>,
    feed: changes::Feed,
    /// Devices whose sync just wrote: the authors of the next commit.
    writers: git_batch::Writers,
}

type Shared = Arc<Vault>;

/// The vault's routes, for the vault at `root`, and its stamp as it changes. Must run inside the
/// tokio runtime: it starts watching the vault.
pub fn routes<S: Clone + Send + Sync + 'static>(
    root: PathBuf,
) -> (Router<S>, latest::Receiver<String>) {
    let links = Arc::new(index::Index::new(root.clone()));
    let (paths, changed) = mpsc::unbounded_channel();
    let todos = watch::start(root.clone(), links.clone(), paths);
    let feed = changes::start(root.clone(), changed);
    let writers = git_batch::Writers::default();
    git_batch::start(root.clone(), &feed, writers.clone());
    let stamp = feed.stamp.clone();
    let vault = Arc::new(Vault {
        root,
        lock: Mutex::new(()),
        todos,
        links,
        feed,
        writers,
    });
    let routes = Router::new()
        .route(r::TODOS, get(stream))
        .route(r::TODO_OP, post(op))
        .route(r::TODO_HISTORY, get(versions))
        .route(r::TODO_RESTORE, post(restore))
        .route(r::BACKLINKS, get(backlinks))
        .route(r::SYNC, post(sync_routes::sync).layer(sync_limit()))
        .route(r::TRASH, get(sync_routes::list))
        .route(r::TRASH_ACTION, post(sync_routes::action))
        .route(r::VAULT_STAMP, get(events::stamp))
        .route(r::EVENTS, get(events::events))
        .route(r::SYNCTHING, get(syncthing::status))
        .route(r::SYNCTHING_RESCAN, post(syncthing::rescan))
        .with_state(vault);
    (routes, stamp)
}

/// A sync body up to what one round carries both ways, pictures as base64 (axum's default is 2 MB).
fn sync_limit() -> axum::extract::DefaultBodyLimit {
    axum::extract::DefaultBodyLimit::max(4 * sync::RESPONSE_BUDGET)
}

async fn stream(State(vault): State<Shared>) -> impl IntoResponse {
    let lists =
        futures::stream::unfold((vault.todos.clone(), true), |(mut rx, first)| async move {
            if !first {
                rx.changed().await.ok()?;
            }
            let now = rx.borrow_and_update().clone();
            Some((Event::Todos(now), (rx, false)))
        });
    crate::sse(lists)
}

async fn op(State(vault): State<Shared>, Json(op): Json<TodoOp>) -> Response {
    let done = blocking(vault, move |v| {
        let _held = v.lock.lock().unwrap_or_else(|e| e.into_inner());
        file::apply(&v.root, &op)
    });
    match done.await {
        Ok(Ok(undo)) => Json(undo).into_response(),
        Ok(Err(refused)) => {
            let code = match refused {
                Refused::Gone => StatusCode::CONFLICT,
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            (code, format!("{refused:?}")).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn versions(State(vault): State<Shared>) -> Response {
    let list = blocking(vault, |v| Ok(history::list(&v.root, VERSIONS)));
    match list.await {
        Ok(list) => Json(list).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

async fn restore(State(vault): State<Shared>, Json(to): Json<Restore>) -> Response {
    let done = blocking(vault, move |v| {
        let _held = v.lock.lock().unwrap_or_else(|e| e.into_inner());
        file::restore(&v.root, &to.name)
    });
    match done.await {
        Ok(()) => StatusCode::NO_CONTENT.into_response(),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => StatusCode::NOT_FOUND.into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, e.to_string()).into_response(),
    }
}

#[derive(serde::Deserialize)]
struct Asked {
    path: String,
}

async fn backlinks(State(vault): State<Shared>, Query(q): Query<Asked>) -> Response {
    let found = blocking(vault, move |v| Ok(v.links.backlinks(&q.path)));
    match found.await {
        Ok(found) => Json(found).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, e.to_string()).into_response(),
    }
}

/// Runs file work off the async threads.
async fn blocking<T: Send + 'static>(
    vault: Shared,
    job: impl FnOnce(&Vault) -> std::io::Result<T> + Send + 'static,
) -> std::io::Result<T> {
    tokio::task::spawn_blocking(move || job(&vault))
        .await
        .unwrap_or_else(|e| Err(std::io::Error::other(e)))
}
