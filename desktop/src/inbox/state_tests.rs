//! Tests of `state`: who is listed, answering in place and moving on, the agent's own question.

use super::*;
use valerie_proto::Choice;

fn id(pid: u32) -> AgentId {
    agent(pid, Status::Idle).id()
}

fn agent(pid: u32, status: Status) -> Agent {
    Agent {
        host: String::new(),
        pid,
        name: format!("a{pid}"),
        cwd: "/".into(),
        status,
        last: Vec::new(),
    }
}

fn ask(keys: &[&str]) -> Ask {
    let choices = keys.iter().map(|k| Choice {
        key: (*k).into(),
        label: format!("choice {k}"),
        ..Choice::default()
    });
    Ask {
        title: "Bash command".into(),
        choices: choices.collect(),
        ..Ask::default()
    }
}

fn inbox() -> Inbox {
    let mut b = Inbox::default();
    b.agents(&[
        agent(1, Status::Waiting),
        agent(2, Status::Busy),
        agent(3, Status::Waiting),
    ]);
    b.ask(&id(1), Some(ask(&["1", "2"])));
    b.ask(&id(3), Some(ask(&["1", "2", "3"])));
    b
}

#[test]
fn the_waiting_agents_are_listed_in_the_order_they_came() {
    let mut b = inbox();
    assert_eq!(b.followed(), [id(1), id(3)]);
    b.agents(&[
        agent(4, Status::Waiting),
        agent(3, Status::Waiting),
        agent(1, Status::Waiting),
    ]);
    assert_eq!(b.followed(), [id(1), id(3), id(4)]);
    b.agents(&[agent(4, Status::Waiting)]);
    assert_eq!(b.followed(), [id(4)]);
    assert_eq!(b.sel, 0);
}

#[test]
fn a_digit_answers_the_lit_agent_and_the_next_one_lights() {
    let mut b = inbox();
    assert_eq!(b.key("9"), Do::None, "no such choice");
    assert_eq!(b.key("2"), Do::Answer(id(1), "2".into()));
    assert_eq!(b.rows[0].answered.as_deref(), Some("choice 2"));
    assert_eq!((b.sel, b.open_count()), (1, 1));
    assert_eq!(b.key("3"), Do::Answer(id(3), "3".into()));
    assert_eq!(b.open_count(), 0);
    assert_eq!(b.key("1"), Do::None, "answered already");
    b.failed(&id(3));
    assert_eq!(b.open_count(), 1);
}

#[test]
fn an_answered_agent_folds_until_it_asks_again() {
    let mut b = inbox();
    b.key("1");
    b.agents(&[agent(1, Status::Busy), agent(3, Status::Waiting)]);
    assert_eq!((b.rows.len(), b.rows[0].ask.clone()), (2, None));
    assert_eq!(b.followed(), [id(3)]);
    b.agents(&[agent(1, Status::Waiting), agent(3, Status::Waiting)]);
    assert!(b.rows[0].open());
    b.key("k");
    b.ask(&id(1), Some(ask(&["1"])));
    b.key("1");
    b.ask(&id(1), None);
    assert!(!b.rows[0].open());
    b.ask(&id(1), Some(ask(&["1", "2"])));
    assert!(b.rows[0].open(), "its next question");
}

#[test]
fn keys_move_go_and_close() {
    let mut b = inbox();
    for (key, sel) in [("j", 1), ("j", 1), ("k", 0), ("down", 1), ("up", 0)] {
        assert_eq!(b.key(key), Do::None);
        assert_eq!(b.sel, sel, "{key}");
    }
    assert_eq!(b.key("enter"), Do::Go(id(1)));
    assert_eq!(b.key("q"), Do::Close);
    assert_eq!(Inbox::default().key("enter"), Do::None);
}

#[test]
fn its_question_is_the_last_line_asking() {
    let mut b = inbox();
    let text = "I looked.\nShould I **push** it? Or wait.\nIt built. Shall I ship `v2`?";
    b.said(
        &id(1),
        &[
            Message::said(Role::Assistant, text),
            Message::said(Role::User, "hm"),
        ],
    );
    assert_eq!(b.rows[0].said.as_deref(), Some("Shall I ship v2?"));
    assert_eq!(question("No question."), None);
}

#[test]
fn a_question_read_before_shows_but_takes_no_answer_until_read_again() {
    let mut b = Inbox::default();
    b.agents(&[agent(1, Status::Waiting)]);
    b.remember(&id(1), Some(ask(&["1", "2"])));
    assert!(b.asked());
    assert_eq!(b.choose("1"), Do::None);
    b.ask(&id(1), Some(ask(&["1", "2"])));
    b.remember(&id(1), Some(ask(&["9"])));
    assert_eq!(b.choose("1"), Do::Answer(id(1), "1".into()));
}
