//! An agent's own terminal for the phone, as the old agent hub served it: its pane's last lines
//! with their colours (`GET /agents/{pid}/terminal`) and keys typed into it
//! (`POST /agents/{pid}/keys`, each checked before any is typed).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::terminal::{named, Key, Keys, Terminal, KEYS_MAX, TEXT_MAX};

use super::answer::pane;
use super::tmux::tmux;
use crate::AppState;

type Refusal = (StatusCode, String);

/// How many lines of its history come with the screen (the hub's).
const LINES: u32 = 150;
/// A capture bigger than this is taken again with half the lines (cutting its start would lose
/// the colour it begins with).
const CAPTURE_MAX: usize = 2 << 20;

/// `GET /agents/{pid}/terminal`: 404 for an unknown agent, 409 outside tmux or once it's gone.
pub async fn terminal(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
) -> Result<Json<Terminal>, Refusal> {
    let (session, pane) = pane(&state, pid)?;
    let gone = || (StatusCode::CONFLICT, "the pane is gone".to_string());
    let size = tmux(
        &session,
        &[
            "display-message",
            "-p",
            "-t",
            &pane,
            "#{pane_width} #{pane_height}",
        ],
        None,
    )
    .await;
    let size = size.as_deref().and_then(sizes).ok_or_else(gone)?;
    let mut lines = LINES;
    loop {
        let from = format!("-{lines}");
        let args = ["capture-pane", "-p", "-e", "-J", "-t", &pane, "-S", &from];
        let ansi = tmux(&session, &args, None).await.ok_or_else(gone)?;
        if ansi.len() <= CAPTURE_MAX || lines == 0 {
            let (cols, rows) = size;
            return Ok(Json(Terminal { ansi, cols, rows }));
        }
        lines /= 2;
    }
}

/// tmux's "120 40": (columns, rows).
fn sizes(said: &str) -> Option<(u16, u16)> {
    let mut n = said.split_whitespace().map(str::parse);
    Some((n.next()?.ok()?, n.next()?.ok()?))
}

/// `POST /agents/{pid}/keys`: 204 once typed; 400 when one can't be typed (none is then).
pub async fn keys(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(body): Json<Keys>,
) -> Result<StatusCode, Refusal> {
    let refused = || {
        (
            StatusCode::BAD_REQUEST,
            "that isn't a key it can type".into(),
        )
    };
    let typed = |k: &Key| match k {
        Key::Text(t) => !t.is_empty() && t.len() <= TEXT_MAX && !t.contains('\0'),
        Key::Key(name) => named(name),
    };
    if body.keys.is_empty() || body.keys.len() > KEYS_MAX || !body.keys.iter().all(typed) {
        return Err(refused());
    }
    let (session, pane) = pane(&state, pid)?;
    // Each its own tmux command: text ending in ";" would read as tmux's command separator.
    for k in &body.keys {
        let args = match k {
            Key::Text(t) => vec!["send-keys", "-t", &pane, "-l", "--", t],
            Key::Key(name) => vec!["send-keys", "-t", &pane, name],
        };
        let sent = tmux(&session, &args, None).await;
        sent.ok_or((StatusCode::BAD_GATEWAY, "tmux failed".into()))?;
    }
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_panes_size_is_columns_then_rows() {
        assert_eq!(super::sizes("120 40\n"), Some((120, 40)));
        assert_eq!(super::sizes("120"), None);
    }
}
