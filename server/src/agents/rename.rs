//! Renaming an agent's window (iter-864 `prefix ,`): the tmux window its pane is in takes the
//! new name, so tmux and every app that lists the window show it.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use valerie_proto::Rename;

use super::answer::pane;
use super::list::Session;
use super::tmux::tmux;
use crate::AppState;

/// `POST /agents/{pid}/rename`: 204; 400 for an empty name, 404 for an unknown agent, 409
/// outside tmux.
pub async fn rename(
    State(state): State<AppState>,
    Path(pid): Path<u32>,
    Json(body): Json<Rename>,
) -> Result<StatusCode, (StatusCode, String)> {
    let name = body.name.trim();
    if name.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "an empty name".into()));
    }
    let (session, pane) = pane(&state, pid)?;
    match window(&session, &pane, name).await {
        true => Ok(StatusCode::NO_CONTENT),
        false => Err((StatusCode::BAD_GATEWAY, "tmux kept the old name".into())),
    }
}

/// Names the window `pane` is in `name` (`--`: a name may start with a dash).
async fn window(session: &Session, pane: &str, name: &str) -> bool {
    let args = ["rename-window", "-t", pane, "--", name];
    tmux(session, &args, None).await.is_some()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    fn tmux(socket: &str, args: &[&str]) -> String {
        let mut cmd = Command::new("tmux");
        cmd.env_remove("TMUX")
            .args(["-f", "/dev/null", "-S", socket]);
        String::from_utf8(cmd.args(args).output().unwrap().stdout).unwrap()
    }

    #[tokio::test]
    async fn the_panes_window_takes_the_name() {
        let dir = std::env::temp_dir().join(format!("valerie-rename-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let socket = dir.join("tmux").display().to_string();
        tmux(
            &socket,
            &["new-session", "-d", "-s", "r", "-n", "old", "sleep 60"],
        );
        let pane = tmux(&socket, &["display-message", "-p", "-t", "r", "#{pane_id}"]);
        let session: super::Session =
            serde_json::from_value(serde_json::json!({ "pid": 1, "cwd": "/" })).unwrap();
        let session = super::Session {
            socket: socket.clone(),
            ..session
        };
        assert!(super::window(&session, pane.trim(), "-paper x").await);
        let name = tmux(
            &socket,
            &["display-message", "-p", "-t", "r", "#{window_name}"],
        );
        tmux(&socket, &["kill-session", "-t", "r"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(name.trim(), "-paper x");
    }
}
