//! Paging back through a running agent's conversation (`GET /agents/{pid}/earlier`): its stream
//! opens with the last `recent::TAIL` messages, and the phone asks for the page before what it
//! holds, as it did of the old hub's archive. Read whole from the transcript each time (a page is
//! asked for rarely; a day's transcript takes a second or two).

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use valerie_proto::past::{Earlier, PAGE};
use valerie_proto::Message;

use super::follow::transcript;
use crate::AppState;

/// Where the page ends: before the last `shown` messages, or before the one at `before`.
#[derive(Deserialize)]
pub struct Before {
    shown: Option<usize>,
    before: Option<usize>,
}

/// `GET /agents/{pid}/earlier`: 404 for an unknown agent or one without a transcript (Codex's).
pub async fn earlier(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Query(q): Query<Before>,
) -> Result<Json<Earlier>, StatusCode> {
    let session = state
        .sessions
        .borrow()
        .iter()
        .find(|s| s.pid == pid)
        .cloned();
    let session = session.filter(|s| !s.session_id.is_empty());
    let session = session.ok_or(StatusCode::NOT_FOUND)?;
    let path = transcript(&state.config.claude_dir.join("projects"), &session);
    if !path.exists() {
        return Err(StatusCode::NOT_FOUND);
    }
    let read = tokio::task::spawn_blocking(move || super::recent::read(&path, u64::MAX).1);
    let all = read.await.map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(page(all, &q)))
}

/// The page before what is held: up to `PAGE` messages, and where it starts.
fn page(mut all: Vec<Message>, q: &Before) -> Earlier {
    let end = match (q.before, q.shown) {
        (Some(at), _) => at,
        (None, Some(shown)) => all.len().saturating_sub(shown),
        (None, None) => all.len(),
    };
    let end = end.min(all.len());
    let from = end.saturating_sub(PAGE);
    all.truncate(end);
    Earlier {
        messages: all.split_off(from),
        from,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::Role;

    fn said(n: usize) -> Vec<Message> {
        (0..n)
            .map(|i| Message::said(Role::User, i.to_string()))
            .collect()
    }

    #[test]
    fn a_page_ends_before_what_is_held() {
        let q = |shown, before| Before { shown, before };
        let p = page(said(250), &q(Some(200), None));
        assert_eq!((p.from, p.messages.len()), (0, 50));
        assert_eq!(p.messages.last().unwrap().text, "49");
        let p = page(said(400), &q(Some(200), None));
        assert_eq!((p.from, p.messages[0].text.as_str()), (100, "100"));
        let p = page(said(400), &q(None, Some(100)));
        assert_eq!((p.from, p.messages.len()), (0, 100));
        assert!(page(said(10), &q(Some(50), None)).messages.is_empty());
    }
}
