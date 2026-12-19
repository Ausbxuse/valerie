//! Where an agent's own terminal is: its tmux socket, session, window and pane, and the
//! window's size now (for the desktop to put back when it lets go).

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::PaneAt;

use super::answer::pane;
use super::tmux::tmux;
use crate::AppState;

const FORMAT: &str = "#{session_name}\t#{window_id}\t#{window_width}\t#{window_height}";

/// `GET /agents/{pid}/pane`: 200 with `PaneAt`; 404 for an unknown agent, 409 outside tmux.
pub async fn pane_at(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
) -> Result<Json<PaneAt>, (StatusCode, String)> {
    let (session, pane) = pane(&state, pid)?;
    let says = tmux(
        &session,
        &["display-message", "-p", "-t", &pane, FORMAT],
        None,
    )
    .await;
    let gone = || (StatusCode::CONFLICT, "the pane is gone".to_string());
    let at = says
        .as_deref()
        .and_then(|s| parse(s.trim_end()))
        .ok_or_else(gone)?;
    let (name, window, cols, rows) = at;
    Ok(Json(PaneAt {
        host: crate::hosts::hostname(),
        socket: session.socket.clone(),
        session: name,
        window,
        pane,
        cols,
        rows,
    }))
}

/// `FORMAT`'s line: (session, window, cols, rows).
fn parse(line: &str) -> Option<(String, String, u16, u16)> {
    let mut f = line.split('\t');
    let (s, w) = (f.next()?.to_owned(), f.next()?.to_owned());
    let cols = f.next()?.parse().ok()?;
    let rows = f.next()?.parse().ok()?;
    (!s.is_empty() && w.starts_with('@')).then_some((s, w, cols, rows))
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_session_window_and_size() {
        let at = super::parse("demo\t@0\t120\t40");
        assert_eq!(at, Some(("demo".into(), "@0".into(), 120, 40)));
        assert_eq!(super::parse("demo\t%0\t1\t1"), None);
        assert_eq!(super::parse(""), None);
    }
}
