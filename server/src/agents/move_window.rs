//! Moving an agent's tmux window (a drop on the rail, `Alt-Shift-q`…): it goes just before or
//! after another agent's window in the same tmux session, the windows between stepping over by
//! one (`swap-window`: every number stays in use, so the order holds); the session keeps showing
//! the window it showed.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::Move;

use super::answer::pane;
use super::list::Session;
use super::tmux::tmux;
use crate::AppState;

/// `POST /agents/{pid}/move`: 204; 404 for an unknown agent, 409 outside tmux or when the two
/// windows are not in one tmux session.
pub async fn move_window(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(body): Json<Move>,
) -> Result<StatusCode, (StatusCode, String)> {
    let (session, from) = pane(&state, pid)?;
    let (other, to) = pane(&state, body.to)?;
    if session.socket != other.socket {
        return Err((StatusCode::CONFLICT, "another tmux server".into()));
    }
    beside(&session, &from, &to, body.after)
        .await
        .map_err(|why| (StatusCode::CONFLICT, why))?;
    super::list::tmux_changed();
    Ok(StatusCode::NO_CONTENT)
}

/// Moves the window of pane `from` just before (or `after`) the window of pane `to`.
async fn beside(session: &Session, from: &str, to: &str, after: bool) -> Result<(), String> {
    let place = async |pane: &str| {
        let args = [
            "display-message",
            "-p",
            "-t",
            pane,
            "#{session_id}\t#{window_id}",
        ];
        let out = tmux(session, &args, None).await.ok_or("no such pane")?;
        let (s, w) = out.trim().split_once('\t').ok_or("tmux said nothing")?;
        Ok::<_, String>((s.to_owned(), w.to_owned()))
    };
    let ((s, mover), (s_to, target)) = (place(from).await?, place(to).await?);
    if s != s_to {
        return Err("another tmux session".into());
    }
    let list = ["list-windows", "-t", &s, "-F", "#{window_id}"];
    let ids = tmux(session, &list, None).await.ok_or("no windows")?;
    let ids: Vec<&str> = ids.lines().collect();
    let shown = ["display-message", "-p", "-t", &s, "#{window_id}"];
    let shown = tmux(session, &shown, None).await.ok_or("no window shown")?;
    let swaps = steps(&ids, &mover, &target, after);
    if swaps.is_empty() {
        return Ok(());
    }
    let at = |w: &str| format!("{s}:{w}");
    let mut args: Vec<String> = Vec::new();
    for w in swaps {
        let swap = ["swap-window", "-d", "-s", &at(&mover), "-t", &at(w), ";"];
        args.extend(swap.map(String::from));
    }
    args.extend(["select-window", "-t", &at(shown.trim())].map(String::from));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    tmux(session, &args, None)
        .await
        .map(drop)
        .ok_or("tmux refused".into())
}

/// The windows `mover` swaps with, in turn, to stand just before (or `after`) `to` among `ids`
/// (the session's windows in order).
fn steps<'a>(ids: &[&'a str], mover: &str, to: &str, after: bool) -> Vec<&'a str> {
    let at = |w| ids.iter().position(|i| *i == w);
    let (Some(from), Some(to)) = (at(mover), at(to)) else {
        return Vec::new();
    };
    let dest = match (from < to, after) {
        (true, true) | (false, false) => to,
        (true, false) => to - 1,
        (false, true) => to + 1,
    };
    match dest > from {
        true => ids[from + 1..=dest].to_vec(),
        false => ids[dest..from].iter().rev().copied().collect(),
    }
}

#[cfg(test)]
#[path = "move_window_tests.rs"]
mod tests;
