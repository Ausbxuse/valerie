//! Sending to a Codex agent at work: the message goes into its own queue (Tab, as iter-864's
//! Queue did; Enter would steer the turn) and counts as sent once its queue on screen shows it.

use std::sync::LazyLock;
use std::time::Duration;

use axum::http::StatusCode;
use tokio::sync::watch;

use super::screen;
use crate::agents::list::Session;
use crate::agents::send::{paste, squash};
use crate::agents::tmux::{screen as pane_text, tmux};

/// Codex folds a paste into its composer; a Tab arriving before that is lost.
const SETTLE: Duration = Duration::from_millis(300);
/// How often, and how long apart, the queue is looked at after the Tab.
const LOOKS: u32 = 8;
const DRAWN: Duration = Duration::from_millis(250);

/// Bumped each time a message is queued: followers read the queue on screen again (Codex
/// writes nothing to its rollout when it queues).
pub static QUEUED: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::Sender::new(0));

/// Queues `text` in the agent's pane: 204 once its queue shows it.
pub async fn queue(
    session: &Session,
    pane: &str,
    text: &str,
) -> Result<StatusCode, (StatusCode, String)> {
    paste(session, pane, text).await;
    tokio::time::sleep(SETTLE).await;
    let tab = tmux(session, &["send-keys", "-t", pane, "Tab"], None).await;
    tab.ok_or((StatusCode::BAD_GATEWAY, "tmux failed".into()))?;
    let want = squash(text);
    for _ in 0..LOOKS {
        tokio::time::sleep(DRAWN).await;
        let shown = pane_text(session, pane).await.unwrap_or_default();
        if screen::queued(&shown).iter().any(|q| squash(q) == want) {
            QUEUED.send_modify(|n| *n += 1);
            return Ok(StatusCode::NO_CONTENT);
        }
    }
    let why = "Codex didn't queue the message";
    Err((StatusCode::GATEWAY_TIMEOUT, why.into()))
}
