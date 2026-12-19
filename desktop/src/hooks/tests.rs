//! Hooks: `[[on]]` tables read in either spelling, variables filled, and which state changes fire.

use super::events::{DONE, NEEDS_INPUT, Seen, event};
use super::*;
use valerie_proto::{Agent, Status};

#[test]
fn on_tables_in_either_spelling() {
    let file = r#"theme = "dark"
[[on]]
event = "agent.done"
run = ["notify-send", "{agent} finished"]
[[on]]
event = "agent.needs_input"
run = "paplay ~/ding.oga"
timeout = 3
[[on]]
event = "agent.done"
"#;
    let hooks = parse(file);
    assert_eq!(hooks.len(), 2, "the one without run is skipped");
    assert_eq!(hooks[0].run, ["notify-send", "{agent} finished"]);
    assert_eq!(hooks[0].timeout, 10);
    assert_eq!(hooks[1].run, ["sh", "-c", "paplay ~/ding.oga"]);
    assert_eq!(hooks[1].timeout, 3);
    assert!(parse("on = 1").is_empty());
    let vars = [("agent", "demo".to_string())];
    assert_eq!(fill("{agent} finished {x}", &vars), "demo finished {x}");
}

#[test]
fn state_changes_fire_once() {
    use Status::*;
    let cases = [
        (Some(Busy), Waiting, Some(NEEDS_INPUT)),
        (None, Waiting, Some(NEEDS_INPUT)),
        (Some(Waiting), Waiting, None),
        (Some(Busy), Idle, Some(DONE)),
        (Some(Waiting), Idle, None),
        (Some(Idle), Busy, None),
    ];
    for (before, now, want) in cases {
        assert_eq!(event(before, now), want, "{before:?} -> {now:?}");
    }
    let agent = |status| Agent {
        host: "hub1".into(),
        pid: 7,
        name: "demo".into(),
        cwd: "/w/proj".into(),
        status,
        last: Vec::new(),
    };
    let mut seen = Seen::default();
    assert!(seen.diff(&[]).is_empty());
    assert!(
        seen.diff(&[agent(Busy)]).is_empty(),
        "the first list is no news"
    );
    let idle = [agent(Idle)];
    let fired = seen.diff(&idle);
    assert_eq!(fired.iter().map(|f| f.0).collect::<Vec<_>>(), [DONE]);
    assert!(seen.diff(&[agent(Idle)]).is_empty());
    let vars = events::vars(&agent(Idle));
    assert!(vars.contains(&("project", "proj".to_string())));
}
