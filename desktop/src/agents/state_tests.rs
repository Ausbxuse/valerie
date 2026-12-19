//! Tests of `state`: opening, results, questions, subagents, what a left agent keeps.

use super::*;
use valerie_proto::{Choice, Role, Status, Subagent, ToolKind, ToolState};

pub(super) fn agent(pid: u32) -> Agent {
    Agent {
        host: String::new(),
        pid,
        name: format!("a{pid}"),
        cwd: "/".into(),
        status: Status::Idle,
        last: Vec::new(),
    }
}

pub(super) fn id(pid: u32) -> AgentId {
    agent(pid).id()
}

fn call(id: &str, subagent: Option<Subagent>) -> Message {
    let tool = Tool {
        id: id.into(),
        kind: ToolKind::Execute,
        command: "ls".into(),
        subagent,
        ..Tool::default()
    };
    Message {
        role: Role::Tool,
        text: "ls".into(),
        tool: Some(tool),
        ..Message::default()
    }
}

pub(super) fn opened() -> Agents {
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![agent(1)]));
    s.select(id(1));
    s
}

#[test]
fn equal_pids_on_two_hosts_stay_apart() {
    let on = |host: &str| Agent {
        host: host.into(),
        ..agent(7)
    };
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![on("hub1"), on("gpu-001")]));
    let there = on("gpu-001").id();
    assert_eq!(s.select(there.clone()), Do::Follow(there.clone()));
    assert_eq!(s.agent().map(|a| a.host.as_str()), Some("gpu-001"));
    assert_eq!(s.select(on("hub1").id()), Do::Follow(on("hub1").id()));
    s.apply(Event::Agents(vec![on("gpu-001")]));
    assert_eq!(s.open, None, "hub1's 7 ended, gpu-001's 7 is another agent");
    assert_eq!(s.ended.map(|a| a.host), Some("hub1".into()));
    assert_eq!(there.to_string(), "gpu-001/7");
}

#[test]
fn nothing_opens_until_picked_and_a_gone_agent_ends() {
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![agent(1), agent(2)]));
    assert_eq!(s.open, None);
    assert_eq!(s.select(id(2)), Do::Follow(id(2)));
    assert_eq!(s.select(id(2)), Do::Nothing);
    s.apply(Event::Reset(vec![Message::said(Role::User, "hi")]));
    s.apply(Event::Queued(vec!["later".into()]));
    s.apply(Event::Agents(vec![agent(1)]));
    assert_eq!(
        (s.open.clone(), s.messages.len(), s.queued.len()),
        (None, 1, 0)
    );
    assert_eq!(s.ended.as_ref().map(|a| a.pid), Some(2));
    assert_eq!(s.submit("still there?".into()), Do::Nothing);
    assert_eq!(s.returned(), None);
    let back = Agent { pid: 9, ..agent(2) };
    s.apply(Event::Agents(vec![agent(1), back]));
    assert_eq!(s.returned(), None, "under a new pid: the shell's reclaim");
    s.apply(Event::Agents(vec![agent(1), agent(2)]));
    assert_eq!(s.returned(), Some(id(2)));
    assert_eq!(s.select(id(2)), Do::Follow(id(2)));
    assert_eq!(s.ended, None);
}

#[test]
fn a_same_named_agent_on_another_machine_never_stands_in() {
    let on = |host: &str, pid| Agent {
        host: host.into(),
        name: "valkrie".into(),
        cwd: "/home/example/src/public/valkrie".into(),
        ..agent(pid)
    };
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![on("hub1", 491023), on("desk", 8989)]));
    s.select(on("desk", 8989).id());
    // the start's first list is the hub's alone (desk's own comes later), or the tunnel dropped
    s.apply(Event::Agents(vec![on("hub1", 491023)]));
    assert_eq!(s.returned(), None, "hub1's valkrie is another agent");
    s.apply(Event::Agents(vec![on("hub1", 491023), on("desk", 8989)]));
    assert_eq!(s.returned(), Some(on("desk", 8989).id()));
}

#[test]
fn a_result_settles_its_call_and_a_subagents() {
    let mut s = opened();
    let sub = Subagent {
        kind: "Explore".into(),
        running: true,
        steps: Vec::new(),
    };
    s.apply(Event::Message(call("t", None)));
    s.apply(Event::Message(call("task", Some(sub))));
    s.apply(Event::Step {
        parent: "task".into(),
        message: call("inner", None),
    });
    for id in ["t", "inner"] {
        s.apply(Event::ToolDone {
            id: id.into(),
            state: ToolState::Done,
            output: "a".into(),
        });
    }
    s.apply(Event::SubagentDone {
        parent: "task".into(),
    });
    let tool = s.messages[0].tool.as_ref().unwrap();
    assert_eq!((tool.state, tool.output.as_str()), (ToolState::Done, "a"));
    let sub = s.messages[1]
        .tool
        .as_ref()
        .unwrap()
        .subagent
        .as_ref()
        .unwrap();
    assert!(!sub.running);
    let inner = sub.steps[0].tool.as_ref().unwrap();
    assert_eq!(inner.state, ToolState::Done);
}

#[test]
fn a_question_is_answered_by_key_or_by_the_marked_choice() {
    let mut s = opened();
    assert_eq!(s.answer(None), Do::Nothing);
    let choice = |k: &str| Choice {
        key: k.into(),
        label: format!("choice {k}"),
        ..Choice::default()
    };
    s.apply(Event::Ask(Some(Ask {
        title: "Bash command".into(),
        choices: vec![choice("1"), choice("2"), choice("3")],
        selected: 1,
        ..Ask::default()
    })));
    assert_eq!(s.answer(None), Do::Answer(id(1), "2".into()));
    s.ask_move(5);
    assert_eq!(s.answer(None), Do::Answer(id(1), "3".into()));
    s.ask_move(-9);
    assert_eq!(s.answer(None), Do::Answer(id(1), "1".into()));
    assert_eq!(s.answer(Some("3")), Do::Answer(id(1), "3".into()));
    assert_eq!(s.answer(Some("7")), Do::Nothing);
    s.answered();
    assert_eq!(
        (s.ask.is_none(), s.ask_at),
        (true, 0),
        "an answered question is gone"
    );
    assert_eq!(s.answer(Some("1")), Do::Nothing);
}

#[test]
fn only_a_working_agent_is_interrupted() {
    let mut s = opened();
    assert_eq!(s.interrupt(), Do::Nothing);
    s.apply(Event::Working(Some(Working::default())));
    assert_eq!(s.interrupt(), Do::Interrupt(id(1)));
    s.apply(Event::Working(None));
    s.list[0].status = Status::Busy;
    assert_eq!(
        s.interrupt(),
        Do::Interrupt(id(1)),
        "busy before its first Working"
    );
}

#[test]
fn a_left_agent_keeps_its_last_messages() {
    let mut s = opened();
    s.apply(Event::Agents(vec![agent(1), agent(2)]));
    for i in 0..220 {
        s.apply(Event::Message(Message::said(
            Role::Assistant,
            format!("m{i}"),
        )));
    }
    assert_eq!(s.glimpse(&id(1)).len(), 220, "open: live");
    s.select(id(2));
    let kept = s.glimpse(&id(1));
    assert_eq!((kept.len(), kept[199].text.as_str()), (200, "m219"));
    assert!(s.glimpse(&id(2)).is_empty() && s.glimpse(&id(3)).is_empty());
}

/// The header's status, the stop button and the "Working" line read one answer: an idle agent
/// opened after a busy one is not busy; a waiting one asks instead.
#[test]
fn busy_is_one_answer() {
    let mut s = opened();
    let busy = Agent {
        status: Status::Busy,
        ..agent(2)
    };
    s.apply(Event::Agents(vec![agent(1), busy]));
    s.select(id(2));
    s.apply(Event::Working(Some(Working::default())));
    assert!(s.busy());
    s.select(id(1));
    assert!(!s.busy(), "the idle agent opened after a busy one");
    s.apply(Event::Working(Some(Working::default())));
    assert!(s.busy());
    s.apply(Event::Ask(Some(Ask::default())));
    assert!(!s.busy(), "asking: the question takes Esc and the button");
    s.apply(Event::Ask(None));
    s.apply(Event::Working(None));
    assert!(!s.busy());
}

#[test]
fn a_chat_seen_before_shows_at_once() {
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![agent(1), agent(2)]));
    s.select(id(1));
    s.apply(Event::Reset(vec![Message::said(Role::User, "hi")]));
    s.select(id(2));
    assert!(s.messages.is_empty(), "never seen");
    s.select(id(1));
    assert_eq!(s.messages[0].text, "hi");
}

#[test]
fn the_servers_answer_replaces_what_was_remembered() {
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![agent(1), agent(2)]));
    s.select(id(1));
    s.apply(Event::Reset(vec![Message::said(Role::User, "hi")]));
    s.apply(Event::Queued(vec!["later".into()]));
    s.select(id(2));
    s.select(id(1));
    assert!(s.awaiting && s.queued == ["later"]);
    s.apply(Event::Reset(vec![Message::said(Role::User, "hi")]));
    assert!(!s.awaiting && s.queued.is_empty(), "taken since");
    s.apply(Event::Queued(vec!["again".into()]));
    s.apply(Event::Reset(Vec::new()));
    assert_eq!(
        s.queued,
        ["again"],
        "a rewind keeps what is told only on change"
    );
}

#[test]
fn disk_answers_only_the_same_still_waiting_thread() {
    let mut s = opened();
    let messages = |text: &str| vec![Message::said(Role::User, text)];
    assert!(!s.recall(&id(2), messages("other")));
    assert!(s.recall(&id(1), messages("before")));
    assert_eq!(s.messages[0].text, "before");
    s.apply(Event::Reset(messages("now")));
    assert!(!s.recall(&id(1), messages("stale")));
    s.select(id(2));
    s.select(id(1));
    assert!(!s.recall(&id(1), messages("stale")));
    assert_eq!(s.messages[0].text, "now");
}

#[test]
fn first_open_shows_a_preview_until_the_reset_even_if_it_is_empty() {
    let mut s = opened();
    s.list[0].last = vec![Message::said(Role::User, "preview")];
    let rows = |s: &Agents| super::super::tail::thread(s, std::time::SystemTime::now());
    assert_eq!(rows(&s).len(), 1);
    assert!(s.messages.is_empty());
    s.apply(Event::Reset(Vec::new()));
    assert!(rows(&s).is_empty());
}
