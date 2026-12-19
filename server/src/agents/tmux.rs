//! Running tmux: one command on a tmux server (`run`), on an agent's own server (`tmux`), and
//! an agent's pane read as text (`screen`).

use std::process::Stdio;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

use super::list::Session;

/// Runs tmux on `socket` (the default server for `None`), `stdin` piped in; its stdout, or
/// `None` when it failed.
pub async fn run(socket: Option<&str>, args: &[&str], stdin: Option<&str>) -> Option<String> {
    let mut cmd = Command::new("tmux");
    if let Some(socket) = socket {
        cmd.args(["-S", socket]);
    }
    let input = if stdin.is_some() {
        Stdio::piped()
    } else {
        Stdio::null()
    };
    cmd.args(args).stdin(input).stdout(Stdio::piped());
    let mut child = cmd.spawn().ok()?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        pipe.write_all(text.as_bytes()).await.ok()?;
    }
    let out = child.wait_with_output().await.ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Runs tmux on the agent's own server.
pub async fn tmux(session: &Session, args: &[&str], stdin: Option<&str>) -> Option<String> {
    let socket = Some(session.socket.as_str()).filter(|s| !s.is_empty());
    run(socket, args, stdin).await
}

/// The text on the agent's pane now.
pub async fn screen(session: &Session, pane: &str) -> Option<String> {
    tmux(session, &["capture-pane", "-p", "-t", pane], None).await
}
