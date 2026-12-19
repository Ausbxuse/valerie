//! Tests of `steps`: which calls fold, the summary's words, a command's class.

use valerie_proto::agents::{Message, Role, Tool, ToolKind, ToolState};

use super::{Body, rows};
use crate::agents::fold::{Fold, command_class};

fn call(id: &str, kind: ToolKind, command: &str, state: ToolState) -> Message {
    Message {
        role: Role::Tool,
        text: format!("Tool {id}"),
        tool: Some(Tool {
            id: id.into(),
            kind,
            command: command.into(),
            state,
            ..Tool::default()
        }),
        ..Message::default()
    }
}

fn done(id: &str, kind: ToolKind, command: &str) -> Message {
    call(id, kind, command, ToolState::Done)
}

/// A row as its key, a fold as "key: summary (steps)".
fn shape(messages: &[Message]) -> Vec<String> {
    let one = |r: super::Row| match r.body {
        Body::Group { summary, steps } => format!("{}: {summary} ({})", r.key, steps.len()),
        _ => r.key,
    };
    rows(messages).into_iter().map(one).collect()
}

#[test]
fn quiet_runs_fold() {
    use ToolKind::{Edit, Execute, Other, Read, Search, Think};
    let r = |k| done(k, Read, "");
    let s = |k| done(k, Search, "");
    let c = |k| done(k, Execute, "cargo build");
    let said = |role, t: &str| Message::said(role, t);
    let cases: Vec<(Vec<Message>, &[&str])> = vec![
        (vec![c("1"), c("2")], &["g:1: Ran 2 commands (2)"]),
        (
            vec![r("1"), r("2"), r("3"), s("4"), s("5"), c("6")],
            &["g:1: Read 3 files · searched 2× · ran 1 command (6)"],
        ),
        (
            vec![s("1"), done("2", Other, "")],
            &["g:1: Searched once · used 1 tool (2)"],
        ),
        (
            vec![done("1", Execute, "ls"), done("2", Think, "")],
            &["g:1: Listed 1 folder · ran 1 subagent (2)"],
        ),
        (
            vec![done("1", Execute, "rg -n x a.rs"), c("2")],
            &["g:1: Searched once · ran 1 command (2)"],
        ),
        (
            vec![
                c("1"),
                c("2"),
                done("3", Edit, ""),
                c("4"),
                c("5"),
                call("6", Execute, "make", ToolState::Failed),
                call("7", Execute, "make", ToolState::Running),
                c("8"),
            ],
            &[
                "g:1: Ran 2 commands (2)",
                "t:3",
                "g:4: Ran 2 commands (2)",
                "t:6",
                "t:7",
                "t:8",
            ],
        ),
        (
            vec![
                said(Role::User, "hi"),
                c("1"),
                said(Role::Assistant, "ok"),
                c("2"),
                c("3"),
            ],
            &["m:0", "t:1", "m:2", "g:2: Ran 2 commands (2)"],
        ),
        (vec![c("1")], &["t:1"]),
        (vec![], &[]),
    ];
    for (messages, want) in cases {
        assert_eq!(shape(&messages), want, "{messages:?}");
    }
}

#[test]
fn a_steps_line() {
    let mut failed = call(
        "1",
        ToolKind::Execute,
        "cargo test\n--release",
        ToolState::Failed,
    );
    if let Some(t) = failed.tool.as_mut() {
        t.output = "Exit code 101\nerror".into();
    }
    let running = call("2", ToolKind::Execute, "make", ToolState::Running);
    let read = done("3", ToolKind::Read, "");
    let lines: Vec<(String, String, bool, String, bool)> = rows(&[failed, running, read])
        .into_iter()
        .filter_map(|r| match r.body {
            Body::Step(s) => Some((
                s.verb.clone(),
                s.label.clone(),
                s.mono,
                s.detail.clone(),
                s.expandable(),
            )),
            _ => None,
        })
        .collect();
    let want = [
        ("Ran", "cargo test", true, "exit 101", true),
        ("Running", "make", true, "", false),
        ("", "Tool 3", false, "", false),
    ];
    let want: Vec<_> = want
        .iter()
        .map(|(v, l, m, d, e)| (v.to_string(), l.to_string(), *m, d.to_string(), *e))
        .collect();
    assert_eq!(lines, want);
}

#[test]
fn command_classes() {
    let classes = [
        ("cargo test", Fold::Command),
        ("cat a.rs | head -5", Fold::Read),
        ("sed -n 1,20p a.rs", Fold::Read),
        ("sed -i s/a/b/ a.rs", Fold::Command),
        ("cd /x && rg foo", Fold::Search),
        ("cat a | grep b", Fold::Search),
        ("ls -la", Fold::List),
        ("git status", Fold::Read),
        ("git grep x", Fold::Search),
        ("git push", Fold::Command),
        ("FOO=1 cat a 2>&1", Fold::Read),
        ("/usr/bin/cat a", Fold::Read),
        ("echo hi", Fold::Command),
    ];
    for (cmd, want) in classes {
        assert_eq!(command_class(cmd), want, "{cmd}");
    }
}

#[test]
fn an_open_steps_body() {
    let mut m = call(
        "1",
        ToolKind::Execute,
        "cargo test\n--release",
        ToolState::Failed,
    );
    if let Some(t) = m.tool.as_mut() {
        t.output = "Exit code 101\nerror\n".into();
    }
    let Some(Body::Step(step)) = rows(&[m]).pop().map(|r| r.body) else {
        panic!("a step");
    };
    let want = ["cargo test", "--release", "", "Exit code 101", "error"];
    assert_eq!(step.body(), want);
    let short = done("2", ToolKind::Execute, "ls");
    let Some(Body::Step(step)) = rows(&[short]).pop().map(|r| r.body) else {
        panic!("a step");
    };
    assert!(step.body().is_empty() && !step.expandable());
}

#[test]
fn thoughts_turns_and_the_tail() {
    use crate::agents::state::{Agents, Pending};
    use std::time::{Duration, UNIX_EPOCH};
    use valerie_proto::{Turn, Working};
    let reply = Message {
        thought_ms: 12_000,
        ..Message::said(Role::Assistant, "ok")
    };
    let end = Message {
        role: Role::Turn,
        turn: Some(Turn {
            ms: 192_000,
            tokens: 9,
            end_ms: 0,
        }),
        ..Message::default()
    };
    let words = |rows: Vec<super::Row>| -> Vec<String> {
        rows.into_iter()
            .map(|r| match r.body {
                Body::Quiet(w) | Body::Foot { words: w, .. } => format!("{}: {w}", r.key),
                Body::Unsent(t, note) => format!("{}: {t} ({})", r.key, note.words()),
                _ => r.key,
            })
            .collect()
    };
    let got = words(rows(&[Message::said(Role::User, "hi"), reply, end]));
    assert_eq!(
        got,
        ["m:0", "th:0: Thought for 12s", "m:1", "m:2: 3m 12s · 9 tok"]
    );
    let now = UNIX_EPOCH + Duration::from_secs(1000);
    let busy = busy_agent();
    let state = Agents {
        open: Some(busy.id()),
        list: vec![busy],
        working: Some(Working {
            since_ms: 1000 * (1000 - 185),
            tokens: 980,
        }),
        pending: Some(Pending {
            text: "go".into(),
            failed: Some("504".into()),
            idle: true,
            users: 0,
            queue: 0,
        }),
        queued: vec!["later".into()],
        ..Agents::default()
    };
    let got = words(super::super::tail::tail(&state, now));
    let want = [
        "live: Working · 3m · 980 tok",
        "q:0: later (queued)",
        "pending: go (not sent: 504)",
    ];
    assert_eq!(got, want);
}

#[test]
fn a_reply_the_user_answered_has_its_foot() {
    let said = |r, t| Message::said(r, t);
    let got: Vec<String> = rows(&[
        said(Role::User, "a"),
        said(Role::Assistant, "b"),
        said(Role::User, "c"),
    ])
    .into_iter()
    .map(|r| r.key)
    .collect();
    assert_eq!(got, ["m:0", "m:1", "ft:2", "m:2"]);
}

/// An agent at work (its status Busy): the tail draws its "Working" line.
fn busy_agent() -> valerie_proto::Agent {
    valerie_proto::Agent {
        host: String::new(),
        pid: 1,
        name: "chat".into(),
        cwd: "/".into(),
        status: valerie_proto::Status::Busy,
        last: Vec::new(),
    }
}
