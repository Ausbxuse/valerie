//! Tests of the thread's rows from Enter to the reply: the sent prompt keeps one row (key, words,
//! place) while the transcript echoes it, whatever comes first.

use std::time::{SystemTime, UNIX_EPOCH};

use valerie_proto::agents::{Message, Role};
use valerie_proto::{Agent, Event, Status, Working};

use super::super::state::Agents;
use super::super::steps::Row;
use super::thread;

fn idle_chat() -> Agents {
    let agent = Agent {
        host: String::new(),
        pid: 1,
        name: "chat".into(),
        cwd: "/".into(),
        status: Status::Idle,
        last: Vec::new(),
    };
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![agent.clone()]));
    s.select(agent.id());
    s.apply(Event::Reset(vec![
        Message::said(Role::User, "fix it"),
        Message::said(Role::Assistant, "done"),
    ]));
    s
}

fn working() -> Event {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    Event::Working(Some(Working {
        since_ms: now.as_millis() as u64,
        tokens: 0,
    }))
}

fn keys(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|r| r.key.as_str()).collect()
}

/// What happens from Enter to the echo, in some order.
#[derive(Clone, Copy)]
enum Step {
    Enter,
    /// Its status: busy.
    Working,
    /// The send's answer.
    Landed,
    /// The transcript's echo of it.
    Echo,
}

fn take(s: &mut Agents, step: Step) {
    match step {
        Step::Enter => drop(s.submit("add a test".into())),
        Step::Working => {
            s.apply(working());
            s.list[0].status = Status::Busy;
        }
        Step::Landed => drop(s.sent(Ok(()))),
        Step::Echo => s.apply(Event::Message(Message::said(Role::User, "add a test"))),
    }
}

#[test]
fn the_sent_prompt_keeps_its_row_through_its_echo_in_either_order() {
    use Step::*;
    // its status first, then the send's answer, then the echo; and the echo before the send's
    // answer (it showed the bubble twice for a frame)
    for steps in [
        [Enter, Working, Landed, Echo],
        [Enter, Echo, Landed, Working],
    ] {
        let mut s = idle_chat();
        assert_eq!(keys(&thread(&s, SystemTime::now())), ["m:0", "m:1", "ft:2"]);
        let mut seen = Vec::new();
        for step in steps {
            take(&mut s, step);
            seen.push(thread(&s, SystemTime::now()));
        }
        let sent = &seen[0];
        assert_eq!(keys(sent), ["m:0", "m:1", "ft:2", "m:2", "live"]);
        for (i, rows) in seen.iter().enumerate() {
            assert_eq!(rows, sent, "step {i}: the same rows from Enter on");
        }
        // the reply comes below it, nothing above changes
        s.apply(Event::Message(Message::said(Role::Assistant, "added")));
        let replied = thread(&s, SystemTime::now());
        assert_eq!(keys(&replied), ["m:0", "m:1", "ft:2", "m:2", "m:3", "live"]);
        assert_eq!(replied[..4], sent[..4]);
    }
}

#[test]
fn a_prompt_sent_to_an_idle_agent_works_until_its_turn_shows_or_fails() {
    let mut s = idle_chat();
    s.submit("add a test".into());
    assert!(s.starting(SystemTime::now()));
    s.apply(Event::Message(Message::said(Role::User, "add a test")));
    assert!(
        s.starting(SystemTime::now()),
        "echoed, its status still to come"
    );
    s.apply(Event::Message(Message::said(Role::Assistant, "added")));
    assert!(!s.starting(SystemTime::now()), "answered");
    let mut s = idle_chat();
    s.submit("add a test".into());
    s.sent(Err("offline".into()));
    assert!(!s.starting(SystemTime::now()), "not sent");
    let rows = thread(&s, SystemTime::now());
    assert_eq!(keys(&rows), ["m:0", "m:1", "ft:2", "pending"]);
}
