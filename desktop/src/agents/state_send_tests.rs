//! Tests of `state`'s sending: one send at a time, the rest held, a refused one retried, words
//! refused while it asks.

use super::super::tests::{agent, id, opened};
use super::super::{ASKING, Agents, Do};
use valerie_proto::{Ask, Event};

#[test]
fn one_send_at_a_time_the_rest_held_and_a_failure_is_kept() {
    let mut s = Agents::default();
    assert_eq!(s.submit("x".into()), Do::Nothing);
    s.apply(Event::Agents(vec![agent(1)]));
    s.select(id(1));
    assert_eq!(s.submit("  ".into()), Do::Nothing);
    assert_eq!(s.submit("hi".into()), Do::Send(id(1), "hi".into()));
    // typed while "hi" is on its way: held, sent once it lands
    assert_eq!(s.submit("then".into()), Do::Hold);
    assert_eq!(s.sent(Err("504".into())), Do::Nothing);
    assert_eq!(
        s.pending.as_ref().and_then(|p| p.failed.as_deref()),
        Some("504")
    );
    // the resend replaces the failed bubble; once it lands the held one goes
    assert_eq!(s.submit("hi".into()), Do::Send(id(1), "hi".into()));
    assert_eq!(s.sent(Ok(())), Do::Send(id(1), "then".into()));
    assert!(s.held.is_empty());
    assert_eq!(s.sent(Ok(())), Do::Nothing);
    assert_eq!(s.pending, None);
}

#[test]
fn a_send_refused_while_it_works_is_held_and_goes_when_the_turn_ends() {
    let mut s = Agents::default();
    s.apply(Event::Agents(vec![agent(1)]));
    s.select(id(1));
    s.apply(Event::Working(Some(Default::default())));
    assert_eq!(
        s.submit("also this".into()),
        Do::Send(id(1), "also this".into())
    );
    assert_eq!(s.retry(), Do::Nothing, "on its way: nothing to retry");
    // Claude Code didn't take it mid-turn: a queued bubble, no failure
    assert_eq!(s.sent(Err("it didn't take the message".into())), Do::Hold);
    assert_eq!(
        (s.pending.is_none(), s.held.clone()),
        (true, vec!["also this".to_owned()])
    );
    assert_eq!(s.retry(), Do::Nothing, "still working");
    s.apply(Event::Working(None));
    assert_eq!(s.retry(), Do::Send(id(1), "also this".into()));
    assert!(s.held.is_empty());
}

#[test]
fn words_sent_while_it_asks_are_refused_unless_a_free_text_choice_was_picked() {
    let mut s = opened();
    s.apply(Event::Ask(Some(Ask::default())));
    assert_eq!(s.submit("plus a note".into()), Do::Refuse(ASKING));
    assert_eq!(s.pending, None, "nothing on its way, no failed bubble");
    s.typing = Some("3".into());
    assert_eq!(
        s.submit("a note".into()),
        Do::Write(id(1), "3".into(), "a note".into())
    );
}

#[test]
fn queued_words_stay_in_the_order_sent_through_each_step() {
    let mut s = opened();
    s.apply(Event::Working(Some(Default::default())));
    let shown = |s: &Agents| -> Vec<String> {
        let unsent = s.unsent().into_iter();
        unsent
            .map(|(_, t, n)| format!("{t} ({})", n.map_or("sent".into(), |n| n.words())))
            .collect()
    };
    assert_eq!(s.submit("A".into()), Do::Send(id(1), "A".into()));
    assert_eq!(shown(&s), ["A (sent)"]);
    assert_eq!(s.submit("B".into()), Do::Hold);
    assert_eq!(shown(&s), ["A (sent)", "B (queued)"]);
    // the transcript lists A queued before its send answers: shown once
    s.apply(Event::Queued(vec!["A".into()]));
    assert_eq!(shown(&s), ["A (queued)", "B (queued)"]);
    // A landed, B goes: it stays below A
    assert_eq!(s.sent(Ok(())), Do::Send(id(1), "B".into()));
    assert_eq!(shown(&s), ["A (queued)", "B (sent)"]);
    s.apply(Event::Queued(vec!["A".into(), "B".into()]));
    assert_eq!(shown(&s), ["A (queued)", "B (queued)"]);
    assert_eq!(s.sent(Ok(())), Do::Nothing);
    assert_eq!(shown(&s), ["A (queued)", "B (queued)"]);
    s.apply(Event::Queued(vec![]));
    assert!(shown(&s).is_empty(), "both taken");
}

#[test]
fn the_same_words_again_show_at_once_beside_their_queued_twin() {
    let mut s = opened();
    s.apply(Event::Working(Some(Default::default())));
    s.apply(Event::Queued(vec!["again".into()]));
    assert_eq!(s.submit("again".into()), Do::Send(id(1), "again".into()));
    assert_eq!(
        s.unsent().len(),
        2,
        "the new one shows before the queue lists it"
    );
    assert_eq!(s.sent(Ok(())), Do::Nothing);
    assert_eq!(s.unsent().len(), 2);
    s.apply(Event::Queued(vec!["again".into(), "again".into()]));
    let keys: Vec<String> = s.unsent().into_iter().map(|(k, ..)| k).collect();
    assert_eq!(keys, ["q:0", "q:1"], "listed: the queue's own bubbles");
}

#[test]
fn a_wrapped_queue_receipt_before_or_after_timeout_prevents_retry() {
    for early in [true, false] {
        let mut s = opened();
        s.apply(Event::Working(Some(Default::default())));
        let text = "corner cutting, and turn";
        let receipt = || Event::Queued(vec!["corner cutting,\nand turn".into()]);
        assert_eq!(s.submit(text.into()), Do::Send(id(1), text.into()));
        if early {
            s.apply(receipt());
        }
        let next = s.sent(Err("504".into()));
        assert_eq!(next, if early { Do::Nothing } else { Do::Hold });
        s.apply(receipt());
        assert_eq!(s.unsent().len(), 1);
        s.apply(Event::Queued(vec![]));
        s.apply(Event::Working(None));
        assert_eq!(s.retry(), Do::Nothing);
        assert!(s.unsent().is_empty());
    }
}

#[test]
fn a_late_echo_retires_only_the_attempted_send() {
    use valerie_proto::{Message, Role};
    let mut s = opened();
    s.apply(Event::Working(Some(Default::default())));
    s.submit("again".into());
    assert_eq!(s.submit("again".into()), Do::Hold);
    assert_eq!(s.sent(Err("504".into())), Do::Hold);
    s.apply(Event::Message(Message {
        role: Role::User,
        text: "again".into(),
        ..Message::default()
    }));
    assert_eq!(s.held, ["again"]);
    s.apply(Event::Working(None));
    assert_eq!(s.retry(), Do::Send(id(1), "again".into()));
}

#[test]
fn an_old_queue_entry_cannot_cancel_a_repeat_but_a_new_one_can() {
    let mut s = opened();
    s.apply(Event::Working(Some(Default::default())));
    s.apply(Event::Queued(vec!["again".into()]));
    s.submit("again".into());
    assert_eq!(s.sent(Err("timeout".into())), Do::Hold);
    s.apply(Event::Queued(vec!["again".into()]));
    assert_eq!(s.held, ["again"]);
    s.apply(Event::Queued(vec!["again".into(), "again".into()]));
    assert!(s.held.is_empty());
    assert_eq!(s.unsent().len(), 2);
}
