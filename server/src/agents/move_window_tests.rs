//! Tests of `move_window`: the swaps a move takes, and a move on a throwaway tmux server.

use std::process::Command;

use super::{beside, steps, Session};

#[test]
fn a_window_steps_over_the_ones_between() {
    let ids = ["@1", "@2", "@3", "@4"];
    assert_eq!(steps(&ids, "@1", "@3", false), ["@2"]);
    assert_eq!(steps(&ids, "@1", "@3", true), ["@2", "@3"]);
    assert_eq!(steps(&ids, "@4", "@1", false), ["@3", "@2", "@1"]);
    assert_eq!(steps(&ids, "@4", "@2", true), ["@3"]);
    assert!(steps(&ids, "@2", "@3", false).is_empty(), "already there");
    assert!(steps(&ids, "@2", "@9", false).is_empty(), "no such window");
}

fn tmux(socket: &str, args: &[&str]) -> String {
    let mut cmd = Command::new("tmux");
    cmd.env_remove("TMUX")
        .args(["-f", "/dev/null", "-S", socket]);
    String::from_utf8(cmd.args(args).output().unwrap().stdout).unwrap()
}

#[tokio::test]
async fn the_window_moves_and_the_shown_one_stays_shown() {
    let dir = std::env::temp_dir().join(format!("valerie-move-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("tmux").display().to_string();
    tmux(
        &socket,
        &["new-session", "-d", "-s", "m", "-n", "a", "sleep 60"],
    );
    for name in ["b", "c", "d"] {
        tmux(
            &socket,
            &["new-window", "-d", "-t", "m", "-n", name, "sleep 60"],
        );
    }
    let pane = |w: &str| {
        let t = format!("m:{w}");
        tmux(&socket, &["display-message", "-p", "-t", &t, "#{pane_id}"])
    };
    let (d, b) = (pane("d"), pane("b"));
    let session: Session =
        serde_json::from_value(serde_json::json!({ "pid": 1, "cwd": "/" })).unwrap();
    let session = Session {
        socket: socket.clone(),
        ..session
    };
    beside(&session, d.trim(), b.trim(), false).await.unwrap();
    let order = tmux(
        &socket,
        &["list-windows", "-t", "m", "-F", "#{window_name}"],
    );
    let shown = tmux(
        &socket,
        &["display-message", "-p", "-t", "m", "#{window_name}"],
    );
    tmux(&socket, &["kill-session", "-t", "m"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        order.split_whitespace().collect::<Vec<_>>(),
        ["a", "d", "b", "c"]
    );
    assert_eq!(shown.trim(), "a");
}
