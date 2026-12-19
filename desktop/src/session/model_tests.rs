//! The saved session's round trip: several windows of each kind, drafts, places, old files.

use super::*;

fn id(host: &str, pid: u32) -> AgentId {
    AgentId {
        host: host.into(),
        pid,
    }
}

fn col(kind: Kind, share: f32) -> Col {
    Col {
        kind,
        share,
        max: false,
    }
}

/// An agent's window, a shell-only one, an empty one, a renamed one, a remote one.
fn windows() -> Vec<Win> {
    let agent = Win {
        cols: vec![
            col(Kind::Agent, 0.5),
            col(Kind::Editor(vec!["/a.rs".into(), "/b.md".into()]), 0.5),
            col(Kind::Todo, 1.0 / 3.0),
        ],
        focus: 1,
        agent: Some(id("", 41)),
        ..Win::default()
    };
    let shell = Win {
        cols: vec![col(Kind::Term("term-2".into()), 1.0)],
        dir: Some("/src/proj".into()),
        ..Win::default()
    };
    let empty = Win {
        dir: Some("~".into()),
        ..Win::default()
    };
    let renamed = Win {
        cols: vec![Col {
            kind: Kind::Viewer("/x.pdf".into()),
            share: 0.4,
            max: true,
        }],
        name: Some("notes".into()),
        root: Some("/srv/notes".into()),
        dir: Some("/srv".into()),
        views: Some(3),
        arrangement: [0, 1, 2, 3],
        ..Win::default()
    };
    let remote = Win {
        cols: vec![col(Kind::Agent, 1.0), col(Kind::Term("term-5".into()), 0.5)],
        agent: Some(id("hub1", 7)),
        agent_name: Some("desky".into()),
        agent_cwd: Some("/home/z/src/desky".into()),
        host: Some("gpu-001".into()),
        ..Win::default()
    };
    vec![agent, shell, empty, renamed, remote]
}

#[test]
fn every_window_comes_back_in_order_with_the_shown_one() {
    let mut s = Session {
        windows: windows(),
        shown: 2,
        ..Session::default()
    };
    s.set_draft(&id("", 41), "half a thought".into());
    s.set_draft(&id("gpu-001", 7), "line one\nline two".into());
    let kept = Kept {
        key: "u-3".into(),
        into: 12.5,
    };
    s.places.insert(("hub1".into(), 9), kept);
    assert_eq!(Session::from_json(&s.to_json()), Some(s));
}

#[test]
fn a_one_window_file_comes_back_as_one_window() {
    let old = r#"{"version": 1, "cols": [{"kind": "term", "arg": "term-1", "share": 1.0}],
        "focus": 0, "agent": null, "host": null, "name": "w", "root": null}"#;
    let s = Session::from_json(old).unwrap();
    assert_eq!(s.windows.len(), 1);
    assert_eq!(s.windows[0].name.as_deref(), Some("w"));
    assert_eq!(s.windows[0].cols[0].kind, Kind::Term("term-1".into()));
}

#[test]
fn drafts_are_kept_per_agent_and_empty_ones_dropped() {
    let mut s = Session::default();
    s.set_draft(&id("", 1), "one".into());
    s.set_draft(&id("h", 1), "other host".into());
    s.set_draft(&id("", 2), "two".into());
    s.set_draft(&id("", 2), String::new());
    assert_eq!(s.drafts.len(), 2);
    assert_eq!(s.take_draft(&id("", 1)), "one");
    assert_eq!(s.take_draft(&id("", 1)), "");
    assert_eq!(s.take_draft(&id("h", 1)), "other host");
}

#[test]
fn a_window_reopens_on_its_picked_host_else_its_agents() {
    let hub1 = id("hub1", 7);
    let here = id("", 7);
    for (picked, agent, want) in [
        (None, Some(&hub1), Some("hub1")),
        (Some("gpu-001"), Some(&hub1), Some("gpu-001")),
        (Some("hub1"), None, Some("hub1")),
        (None, Some(&here), None),
        (None, None, None),
    ] {
        assert_eq!(
            window_host(picked, agent).as_deref(),
            want,
            "{picked:?} {agent:?}"
        );
    }
}

#[test]
fn broken_or_other_files_are_ignored() {
    for text in [
        "",
        "not json",
        "{}",
        r#"{"version": 0, "cols": []}"#,
        r#"{"version": 3, "windows": []}"#,
        r#"{"version": 2, "windows": [{"cols": [{"kind": "rocket", "share": 0.5}]}]}"#,
        r#"{"version": 1, "cols": [{"kind": "term", "share": 0.5}]}"#,
    ] {
        assert_eq!(Session::from_json(text), None, "{text}");
    }
    let bare = Session::from_json(r#"{"version": 2, "windows": [], "shown": 9}"#);
    assert_eq!(bare, Some(Session::default()));
}

/// A session the pid bug filled (each agent's window four times, gone pids): one window per
/// agent, the one with the most columns; a window with its own columns always stays.
#[test]
fn duplicate_windows_of_one_agent_collapse() {
    let win = |pid, name: &str, cols: Vec<Kind>| Win {
        cols: cols.into_iter().map(|k| col(k, 0.5)).collect(),
        agent: Some(id("hub1", pid)),
        agent_name: Some(name.into()),
        agent_cwd: Some("/demo".into()),
        ..Win::default()
    };
    let term = || Kind::Term("term-1".into());
    let mut windows = vec![
        win(1, "a", vec![Kind::Agent]),
        win(2, "b", vec![Kind::Agent, term()]),
        win(11, "a", vec![Kind::Agent]),
        win(12, "b", vec![Kind::Agent]),
        win(21, "a", vec![Kind::Agent, Kind::Todo]),
        win(22, "b", vec![Kind::Agent]),
        win(31, "", vec![Kind::Agent]),
        win(32, "", vec![Kind::Agent]),
        Win {
            agent: Some(id("gpu-001", 1)),
            ..win(1, "a", vec![Kind::Agent])
        },
    ];
    windows[1].agent_cwd = Some("/demo".into());
    let session = Session {
        windows,
        shown: 5,
        ..Session::default()
    };
    let back = Session::from_json(&session.to_json()).unwrap();
    let pids: Vec<u32> = (back.windows.iter())
        .map(|w| w.agent.as_ref().unwrap().pid)
        .collect();
    assert_eq!(pids, vec![2, 21, 31, 32, 1]);
    assert_eq!(back.shown, 0, "the shown duplicate of b became b's window");
    assert_eq!(Session::from_json(&back.to_json()), Some(back));
}

/// The pixconv sequence: the app adopted two demo worlds' agents (one world restarted under new
/// pids and reclaimed, the other's agents gone for good). Saved, the gone world's app-made
/// windows go; one with its own column stays; a host not listing yet keeps its windows.
#[test]
fn gone_agents_app_windows_are_not_kept() {
    let win = |host: &str, pid, cols: Vec<Kind>| Win {
        cols: cols.into_iter().map(|k| col(k, 0.5)).collect(),
        agent: Some(id(host, pid)),
        agent_name: Some(format!("demo-{pid}")),
        agent_cwd: Some("/other-world".into()),
        ..Win::default()
    };
    let term = || Kind::Term("term-1".into());
    let mut windows = vec![
        win("hub1", 101, vec![Kind::Agent, term()]),
        win("hub1", 102, vec![Kind::Agent]),
        win("hub1", 7, vec![Kind::Agent]),
        win("hub1", 8, vec![Kind::Agent, term()]),
        win("hub1", 9, vec![Kind::Agent]),
        win("gpu-001", 5, vec![Kind::Agent]),
    ];
    windows[4].name = Some("kept".into());
    let mut session = Session {
        windows,
        shown: 2,
        ..Session::default()
    };
    session.drop_gone(&[id("hub1", 101), id("hub1", 102)]);
    let pids: Vec<u32> = (session.windows.iter())
        .map(|w| w.agent.as_ref().unwrap().pid)
        .collect();
    assert_eq!(pids, vec![101, 102, 8, 9, 5]);
    assert_eq!(
        session.shown, 2,
        "the shown gone window's place goes to the next"
    );
    let mut none = session.clone();
    none.drop_gone(&[]);
    assert_eq!(none, session, "nothing listed yet: nothing dropped");
}

/// The user's 12-17 session: hub1's valkrie (pid 491023) bound to six windows, each with its
/// terminal, among others; desk's valkrie (same name and folder) shown. One window each after a
/// load; the shown one stays shown.
#[test]
fn windows_of_the_same_agent_merge_into_one() {
    let win = |host: &str, pid, cols: Vec<Kind>| Win {
        cols: cols.into_iter().map(|k| col(k, 0.5)).collect(),
        agent: Some(id(host, pid)),
        agent_name: Some("valkrie".into()),
        agent_cwd: Some("/home/example/src/public/valkrie".into()),
        ..Win::default()
    };
    let term = |n: u32| Kind::Term(format!("term-{n}"));
    let web = || Kind::Browser("http://localhost".into());
    let windows = vec![
        win("hub1", 7, vec![Kind::Agent, term(1)]),
        win("hub1", 491023, vec![Kind::Agent, term(2)]),
        win("hub1", 491023, vec![Kind::Agent, term(3)]),
        win("desk", 8989, vec![Kind::Agent, web(), term(1)]),
        win("hub1", 491023, vec![Kind::Agent, web(), term(4)]),
        win("hub1", 491023, vec![Kind::Agent, term(5)]),
    ];
    let pids = |s: &Session| -> Vec<u32> {
        (s.windows.iter())
            .map(|w| w.agent.as_ref().unwrap().pid)
            .collect()
    };
    let session = Session {
        windows: windows.clone(),
        shown: 3,
        ..Session::default()
    };
    let back = Session::from_json(&session.to_json()).unwrap();
    assert_eq!(pids(&back), vec![7, 8989, 491023]);
    assert_eq!(
        back.windows[2].cols.len(),
        3,
        "the one with the most columns"
    );
    assert_eq!(back.shown, 1, "desk's valkrie still shown");
    let shown_dup = Session {
        windows,
        shown: 5,
        ..Session::default()
    };
    let back = Session::from_json(&shown_dup.to_json()).unwrap();
    assert_eq!(pids(&back), vec![7, 8989, 491023]);
    assert_eq!(back.windows[2].cols[1].kind, term(5), "the shown one kept");
    assert_eq!(back.shown, 2);
}
