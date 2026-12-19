//! `GET /agents/{pid}/stream`: one agent's conversation as events, from what `follow` reports.

use axum::extract::{Path as Route, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use futures::StreamExt;
use valerie_proto::Event;

use super::follow::{follow, Update};
use super::recent::TAIL;
use super::transcript::Entry;
use crate::AppState;

/// `GET /agents/{pid}/stream`.
pub async fn stream(
    State(state): State<AppState>,
    Route(pid): Route<u32>,
) -> Result<impl IntoResponse, StatusCode> {
    let known = state.sessions.borrow().iter().any(|s| s.pid == pid);
    if !known {
        return Err(StatusCode::NOT_FOUND);
    }
    let updates = futures::stream::unfold(follow(&state, pid), |mut rx| async move {
        Some((rx.recv().await?, rx))
    });
    let events = updates.flat_map(|update| {
        futures::stream::iter(match update {
            Update::Reset(all) => {
                vec![Event::Reset(all[all.len().saturating_sub(TAIL)..].to_vec())]
            }
            Update::Entries(new) => new.into_iter().filter_map(event).collect(),
            Update::Events(events) => events,
        })
    });
    Ok(crate::sse(events))
}

fn event(entry: Entry) -> Option<Event> {
    match entry {
        Entry::Said(message) => Some(Event::Message(message)),
        Entry::Result(id, state, output) => Some(Event::ToolDone { id, state, output }),
        Entry::Queue(queued) => Some(Event::Queued(queued)),
        // The turn's tokens travel in `Event::Working`.
        Entry::Tokens(_) => None,
    }
}
