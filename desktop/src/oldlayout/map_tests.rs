//! The old windows' mapping: each column kind, hosts, agents matched or left out, the merge, and
//! (with `VALERIE_OLD_LAYOUT_TEST` naming a copy of the user's file) the real layout.

use serde_json::{Value, json};
use valerie_proto::{Agent, AgentId, Status};

use super::*;

fn agent(host: &str, pid: u32, name: &str) -> Agent {
    Agent {
        host: host.into(),
        pid,
        name: name.into(),
        cwd: "/w".into(),
        status: Status::Idle,
        last: Vec::new(),
    }
}

fn col(id: u64, pane: Value, width: Value) -> Value {
    json!({ "id": id, "content": "single", "pane": pane, "width": width, "full": false })
}

/// The real file's shapes: a local agent window with a browser and two terminals, a remote
/// one with its shell's tailnet address, a shell-only one, an editor.
fn layout() -> Value {
    let p = |x: f64| json!({ "proportion": x });
    json!({ "windows": [
        { "n": 2, "name": "valkrie", "root": "/v", "agent": "desk:%18:5738:@16:13511",
          "strip": { "focus": 2, "columns": [
            col(1, json!({"kind": "agent", "agent": "desk:%18:5738:@16:13511"}), p(0.6666667)),
            col(2, json!({"kind": "browser", "url": "http://192.0.2.1:8794/"}), p(0.5)),
            col(3, json!({"kind": "terminal", "tmux": "%0"}), p(0.5)),
            col(4, json!({"kind": "editor", "path": null}), json!("reading")),
            col(5, json!({"kind": "files", "dir": "/v"}), p(0.5)) ] } },
        { "n": 1011, "name": "rl", "root": "/n", "agent": "gpu-001:%20:7373:@7:7373",
          "shell_host": "192.0.2.8", "shell_session": "main",
          "strip": { "focus": 0, "columns": [
            col(6, json!({"kind": "agent", "agent": "gpu-001:%20:7373:@7:7373"}), p(0.5)),
            col(7, json!({"kind": "terminal", "tmux": null}), p(0.5)) ] } },
        { "n": 1016, "name": "we-teleop", "root": "/we", "agent": null, "shell_host": "192.0.2.4",
          "strip": { "focus": 0, "columns": [
            col(8, json!({"kind": "terminal", "tmux": null}), p(1.0)) ] } }
    ] })
}

fn buffers() -> Value {
    json!({ "version": 1, "windows": { "2": { "current": "/v/Home.md",
        "bufs": [{ "path": "/v/Home.md" }, { "path": "/v/cv.tex" }] } } })
}

fn map(live: &[Agent], windows: &[Win]) -> Vec<Win> {
    let name_of = |h: &str| {
        if h == "192.0.2.8" {
            "gpu-001".into()
        } else {
            "hub1".into()
        }
    };
    let here = Here {
        machine: "desk",
        live,
        windows,
        name_of: &name_of,
    };
    super::windows(&layout(), &buffers(), &here)
}

#[test]
fn every_column_kind_maps_in_order_with_its_width_and_focus() {
    let live = [agent("desk", 5738, "valkrie-1")];
    let w = &map(&live, &[])[0];
    let kinds: Vec<&Kind> = w.cols.iter().map(|c| &c.kind).collect();
    assert_eq!(
        kinds,
        [
            &Kind::Agent,
            &Kind::Browser("http://192.0.2.1:8794/".into()),
            &Kind::Term(String::new()),
            &Kind::Editor(vec!["/v/cv.tex".into(), "/v/Home.md".into()]),
        ]
    );
    assert_eq!((w.cols[0].share, w.cols[3].share), (0.6666667, 0.5));
    assert_eq!(w.focus, 2);
    assert_eq!(
        (w.name.as_deref(), w.root.as_deref(), w.host.as_deref()),
        (Some("valkrie"), Some("/v"), Some("desk"))
    );
    assert_eq!(
        w.agent,
        Some(AgentId {
            host: "desk".into(),
            pid: 5738
        })
    );
    assert_eq!(w.agent_name.as_deref(), Some("valkrie-1"));
}

#[test]
fn hosts_come_from_the_shell_host_by_name_else_the_agents() {
    let ws = map(&[], &[]);
    let hosts: Vec<Option<&str>> = ws.iter().map(|w| w.host.as_deref()).collect();
    assert_eq!(hosts, [Some("desk"), Some("gpu-001"), Some("hub1")]);
}

#[test]
fn an_agent_not_listed_or_already_in_a_window_leaves_no_agent_column() {
    let ws = map(&[], &[]);
    assert!(ws.iter().all(|w| w.agent.is_none() && !w.has_agent_col()));
    assert_eq!(ws[0].cols.len(), 3, "browser, terminal, editor");
    let rl = agent("gpu-001", 7373, "rl");
    let mine = Win {
        agent: Some(rl.id()),
        ..Win::default()
    };
    let ws = map(&[rl], &[mine]);
    assert!(ws[1].agent.is_none(), "its window is there already");
}

#[test]
fn an_agent_matches_by_its_only_namesake_when_its_process_is_gone() {
    let ws = map(&[agent("hub1", 9, "rl")], &[]);
    assert_eq!(
        ws[1].agent,
        Some(AgentId {
            host: "hub1".into(),
            pid: 9
        })
    );
    let twins = [agent("hub1", 9, "rl"), agent("hub1", 10, "rl")];
    assert!(
        map(&twins, &[])[1].agent.is_none(),
        "two of that name: neither"
    );
}

#[test]
fn a_window_imported_before_is_not_added_again() {
    let first = map(&[], &[]);
    assert!(map(&[], &first).is_empty());
}

#[test]
fn new_terminals_take_numbers_no_session_has() {
    let mut w = map(&[], &[]).remove(0);
    let mut taken = vec![1, 2];
    number_terms(&mut w, &mut taken);
    assert_eq!(w.cols[1].kind, Kind::Term("term-3".into()));
    assert_eq!(taken, [1, 2, 3]);
}

#[test]
fn the_users_real_layout_maps_every_window() {
    let Ok(path) = std::env::var("VALERIE_OLD_LAYOUT_TEST") else {
        return;
    };
    let text = std::fs::read_to_string(&path).expect("the copy");
    let layout: Value = serde_json::from_str(&text).unwrap();
    let here = Here {
        machine: "desk",
        live: &[],
        windows: &[],
        name_of: &|h: &str| h.into(),
    };
    let ws = super::windows(&layout, &Value::Null, &here);
    let old = layout["windows"].as_array().unwrap().len();
    assert!(
        ws.len() >= old - 2 && ws.len() <= old,
        "{} of {old}",
        ws.len()
    );
    for w in &ws {
        println!(
            "{:?} {:?} {:?} {:?}",
            w.name,
            w.host,
            w.root,
            w.cols.iter().map(|c| &c.kind).collect::<Vec<_>>()
        );
    }
}
