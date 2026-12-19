//! The phone's long poll (`GET /wait`): one token for everything its quick notifications follow,
//! answered at once when it differs from `since`, else as soon as one of them moves or the wait
//! ends. Its parts: the vault, the app offered, the agents' questions and finishes
//! (`agents::news`), and after a `.` the token of valkrie-sync's own `/wait` (LESLEY's replies,
//! her shares), whose `held` comes along.

use std::time::Duration;

use axum::body::Body;
use axum::extract::{Query, State};
use axum::http::Request;
use axum::Json;
use tokio::sync::watch;
use valerie_proto::sync::Waited;

use crate::agents::news::News;
use crate::AppState;

/// How long `/wait` holds when not told.
const WAIT: u64 = 240;
const WAIT_MAX: u64 = 600;

#[derive(serde::Deserialize)]
pub struct Since {
    #[serde(default)]
    since: String,
    seconds: Option<u64>,
}

/// valkrie-sync's answer: its token and the handoffs it holds back.
#[derive(Default, serde::Deserialize)]
struct Theirs {
    #[serde(default)]
    token: String,
    #[serde(default)]
    held: Vec<String>,
}

pub async fn wait(State(state): State<AppState>, Query(q): Query<Since>) -> Json<Waited> {
    let secs = q.seconds.unwrap_or(WAIT).clamp(1, WAIT_MAX);
    let (mine, theirs) = q.since.split_once('.').unwrap_or((&q.since, ""));
    let mut ours = Ours::follow(&state);
    let base = state.valkrie.as_deref();
    let mut answer = None;
    if ours.token() == mine {
        // valkrie-sync's own wait runs beside ours: whichever answers first ends both (without
        // it, or when it fails, ours alone).
        let asked = async {
            match ask(base, theirs, secs).await {
                Some(got) => got,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            got = asked => answer = Some(got),
            _ = tokio::time::timeout(Duration::from_secs(secs), ours.moved()) => {}
        }
    }
    // (Ours moved first: valkrie-sync's token now, at once, as an empty `since` always differs.)
    let theirs = match answer {
        Some(got) => got,
        None => ask(base, "", 1).await.unwrap_or_default(),
    };
    let token = format!("{}.{}", ours.token(), theirs.token);
    let vault = ours.stamp.borrow().clone();
    let app = *ours.apps.borrow();
    Json(Waited {
        token,
        vault,
        app,
        held: theirs.held,
    })
}

/// This server's part: the vault's stamp, the app offered, the agents' news.
struct Ours {
    stamp: watch::Receiver<String>,
    apps: watch::Receiver<u64>,
    news: News,
}

impl Ours {
    fn follow(state: &AppState) -> Ours {
        Ours {
            stamp: state.stamp.clone(),
            apps: crate::updates::offered(),
            news: News::follow(state),
        }
    }

    /// The token now; what it was read from counts as seen.
    fn token(&mut self) -> String {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.news.now().hash(&mut h);
        let app = *self.apps.borrow_and_update();
        format!(
            "{}-{app}-{:016x}",
            *self.stamp.borrow_and_update(),
            h.finish()
        )
    }

    /// Returns once any part changes after [`Ours::token`].
    async fn moved(&mut self) {
        tokio::select! {
            Ok(()) = self.stamp.changed() => {}
            Ok(()) = self.apps.changed() => {}
            () = self.news.changed() => {}
        }
    }
}

/// valkrie-sync's `/wait` from `since` (its token: hex, else none) for up to `secs`; `None`
/// without one, or when it doesn't answer.
async fn ask(base: Option<&str>, since: &str, secs: u64) -> Option<Theirs> {
    let since = if since.bytes().all(|b| b.is_ascii_hexdigit()) {
        since
    } else {
        ""
    };
    let request = Request::get(format!("/wait?since={since}&seconds={secs}"));
    let answer = crate::hosts::client::send(base?, request.body(Body::empty()).ok()?).await;
    let body = axum::body::to_bytes(Body::new(answer.ok()?.into_body()), 1 << 16).await;
    serde_json::from_slice(&body.ok()?).ok()
}
