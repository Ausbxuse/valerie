//! Tests of matching Codex processes to their rollouts.

use std::collections::HashMap;
use std::path::PathBuf;

use super::*;

fn process(pid: u32, cwd: &str, started: u64, args: &[&str]) -> Proc {
    Proc {
        pid,
        cwd: cwd.into(),
        socket: "/tmp/s".into(),
        pane: format!("%{pid}"),
        started,
        args: args.iter().map(|a| a.to_string()).collect(),
    }
}

fn head(id: &str, cwd: &str, modified: u64) -> Head {
    Head {
        id: id.into(),
        cwd: cwd.into(),
        modified,
    }
}

#[test]
fn each_agent_gets_its_own_rollout() {
    let heads: HashMap<PathBuf, Head> = [
        ("/s/rollout-a.jsonl", head("a", "/w", 100)),
        ("/s/rollout-b.jsonl", head("b", "/w", 300)),
        ("/s/rollout-c.jsonl", head("c", "/w", 400)),
        ("/s/rollout-old.jsonl", head("old", "/x", 50)),
    ]
    .into_iter()
    .map(|(p, h)| (PathBuf::from(p), h))
    .collect();
    let procs = [
        process(1, "/w", 200, &[]),
        process(2, "/w", 250, &[]),
        process(3, "/x", 900, &["resume", "old"]),
        process(4, "/y", 10, &[]),
    ];
    let got: Vec<(u32, String, String)> = sessions(&procs, &heads)
        .into_iter()
        .map(|s| (s.pid, s.session_id, s.tmux))
        .collect();
    let want = [
        (1, "c", "%1"),
        (2, "b", "%2"),
        (3, "old", "%3"),
        (4, "", "%4"),
    ];
    let want: Vec<(u32, String, String)> = want
        .iter()
        .map(|(p, i, t)| (*p, i.to_string(), t.to_string()))
        .collect();
    assert_eq!(got, want);
}

#[test]
fn rollouts_by_name() {
    assert!(is_rollout(std::path::Path::new(
        "/s/2026/12/14/rollout-2026-12-14T10-00-00-t1.jsonl"
    )));
    assert!(!is_rollout(std::path::Path::new("/s/history.jsonl")));
}
