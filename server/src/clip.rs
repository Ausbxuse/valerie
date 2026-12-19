//! One shared clipboard slot: text copied on one device, pasted on another within two minutes.
//! In memory only (never written to disk or the log), text only, at most `clip::MAX` bytes; the
//! event says who set it, never what. Ported from iter-864's server clip.rs.

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use tokio::sync::broadcast;
use valerie_proto::clip::{Clip, ClipSet, NewClip, MAX, TTL_S};
use valerie_proto::{routes, Event};

const TTL: Duration = Duration::from_secs(TTL_S);

struct Kept {
    clip: Clip,
    at: Instant,
}

#[derive(Default)]
pub struct Slot(Mutex<Option<Kept>>);

impl Slot {
    /// `text` copied on `from` at `at`; refused when longer than `MAX`.
    pub fn set(&self, from: &str, text: String, at: Instant) -> Result<ClipSet, String> {
        if text.len() > MAX {
            return Err(format!("more than {} KB", MAX >> 10));
        }
        let set = ClipSet {
            from: from.to_owned(),
            at: crate::transfer::store::now_ms(),
        };
        let clip = Clip {
            text,
            from: set.from.clone(),
            at: set.at,
            age: 0.0,
        };
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = Some(Kept { clip, at });
        Ok(set)
    }

    /// The newest clip if it's younger than two minutes at `now`; an older one is dropped.
    pub fn get(&self, now: Instant) -> Option<Clip> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if slot
            .as_ref()
            .is_some_and(|k| now.saturating_duration_since(k.at) >= TTL)
        {
            *slot = None;
        }
        let kept = slot.as_ref()?;
        let age = now.saturating_duration_since(kept.at).as_secs_f64();
        Some(Clip {
            age,
            ..kept.clip.clone()
        })
    }
}

struct Board {
    slot: Slot,
    set: broadcast::Sender<ClipSet>,
}

type Shared = Arc<Board>;

pub fn routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    let board = Arc::new(Board {
        slot: Slot::default(),
        set: broadcast::Sender::new(16),
    });
    Router::new()
        .route(routes::CLIP, get(read).post(write))
        .route(routes::CLIP_STREAM, get(stream))
        .with_state(board)
}

async fn write(
    State(board): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(new): Json<NewClip>,
) -> Response {
    let from = crate::caller::name(peer.ip(), &headers).await;
    match board.slot.set(&from, new.text, Instant::now()) {
        Ok(set) => {
            let _ = board.set.send(set);
            Json(serde_json::json!({"ok": true})).into_response()
        }
        Err(why) => {
            let why = serde_json::json!({"error": why});
            (StatusCode::PAYLOAD_TOO_LARGE, Json(why)).into_response()
        }
    }
}

async fn read(State(board): State<Shared>) -> Response {
    match board.slot.get(Instant::now()) {
        Some(clip) => Json(clip).into_response(),
        None => {
            let why = serde_json::json!({"error": "nothing on the clipboard"});
            (StatusCode::NOT_FOUND, Json(why)).into_response()
        }
    }
}

async fn stream(State(board): State<Shared>) -> impl IntoResponse {
    let set = board.set.subscribe();
    let events = futures::stream::unfold(set, |mut set| async move {
        loop {
            match set.recv().await {
                Ok(clip) => return Some((Event::Clip(clip), set)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });
    crate::sse(events)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clip_lasts_two_minutes() {
        let s = Slot::default();
        let t0 = Instant::now();
        assert_eq!(s.get(t0), None);
        s.set("desk", "hello".into(), t0).unwrap();
        let c = s.get(t0 + Duration::from_secs(119)).unwrap();
        assert_eq!((c.text.as_str(), c.from.as_str()), ("hello", "desk"));
        assert_eq!(c.age, 119.0);
        assert_eq!(s.get(t0 + Duration::from_secs(120)), None);
        // Gone for good, not back at an earlier look.
        assert_eq!(s.get(t0), None);
        // A newer one replaces it; one too big is refused.
        s.set("desk", "a".into(), t0).unwrap();
        s.set("fold8", "b".into(), t0).unwrap();
        assert_eq!(s.get(t0).unwrap().from, "fold8");
        assert!(s.set("desk", "x".repeat(MAX + 1), t0).is_err());
        assert_eq!(s.get(t0).unwrap().text, "b");
    }
}
