//! Tests of `transcript`: lines to entries, a line split anywhere, a turn's thinking and tokens.

use super::*;

const PROMPT: &str =
    r#"{"type":"user","promptSource":"typed","message":{"role":"user","content":"héllo"}}"#;
const META: &str = r#"{"type":"user","isMeta":true,"message":{"content":"caveat"}}"#;
const SUMMARY: &str = r#"{"type":"user","isVisibleInTranscriptOnly":true,"isCompactSummary":true,"message":{"role":"user","content":"This session is being continued from a previous conversation"}}"#;
const TAG: &str = r#"{"type":"user","message":{"content":"<command-name>/clear</command-name>"}}"#;
const REPLY: &str = r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":""},{"type":"text","text":"pong"}]}}"#;
const TOOL: &str = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"ls\nwc","description":"List files"}}]}}"#;
const RESULT: &str =
    r#"{"type":"user","message":{"content":[{"type":"tool_result","content":"a"}]}}"#;
const INTERRUPTED: &str =
    r#"{"type":"user","message":{"content":"[Request interrupted by user]"}}"#;
const INTERRUPTED_THEN: &str = r#"{"type":"user","message":{"content":"[Request interrupted by user for tool use]\nno, do X instead"}}"#;
const DONE: &str = r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"a"}]}}"#;
const QUEUED: &str = r#"{"type":"queue-operation","operation":"enqueue","content":"later"}"#;

fn said(role: Role, text: &str) -> Entry {
    Entry::Said(Message::said(role, text))
}

fn listed() -> Value {
    serde_json::json!({"type":"tool_use","name":"Bash","input":{"command":"ls\nwc","description":"List files"}})
}

#[test]
fn lines_become_entries() {
    let check = [
        (PROMPT, vec![said(Role::User, "héllo")]),
        (META, vec![]),
        (SUMMARY, vec![]),
        (TAG, vec![]),
        (REPLY, vec![said(Role::Assistant, "pong")]),
        (TOOL, vec![Entry::Said(tools::call(&listed()))]),
        (RESULT, vec![]),
        (
            DONE,
            vec![Entry::Result("t1".into(), ToolState::Done, "a".into())],
        ),
        (QUEUED, vec![Entry::Queue(vec!["later".into()])]),
        ("not json", vec![]),
        (INTERRUPTED, vec![]),
        (INTERRUPTED_THEN, vec![said(Role::User, "no, do X instead")]),
    ];
    for (line, want) in check {
        assert_eq!(
            Tail::default().feed(format!("{line}\n").as_bytes()),
            want,
            "{line}"
        );
    }
}

#[test]
fn a_line_split_anywhere_waits_for_its_end() {
    let bytes = format!("{PROMPT}\n{REPLY}\n");
    for cut in 0..bytes.len() {
        let mut tail = Tail::default();
        let mut got = tail.feed(&bytes.as_bytes()[..cut]);
        got.extend(tail.feed(&bytes.as_bytes()[cut..]));
        assert_eq!(
            got,
            vec![said(Role::User, "héllo"), said(Role::Assistant, "pong")]
        );
        assert_eq!(tail.offset, bytes.len() as u64);
    }
}

#[test]
fn turns_carry_their_thinking_and_tokens() {
    let think = r#"{"type":"assistant","thinkingDurationMs":1500,"message":{"id":"m1","usage":{"output_tokens":40},"content":[{"type":"thinking","thinking":""}]}}"#;
    let text = r#"{"type":"assistant","message":{"id":"m1","usage":{"output_tokens":90},"content":[{"type":"text","text":"done"}]}}"#;
    let end = r#"{"type":"system","subtype":"turn_duration","durationMs":7000}"#;
    let mut tail = Tail::default();
    let got = tail.feed(format!("{think}\n{text}\n{end}\n").as_bytes());
    let reply = Message {
        thought_ms: 1500,
        ..Message::said(Role::Assistant, "done")
    };
    let turn = Message {
        role: Role::Turn,
        turn: Some(valerie_proto::Turn {
            ms: 7000,
            tokens: 90,
            end_ms: 0,
        }),
        ..Message::default()
    };
    let want = [
        Entry::Tokens(40),
        Entry::Said(reply),
        Entry::Tokens(90),
        Entry::Said(turn),
    ];
    assert_eq!(got, want);
    assert_eq!(tail.turns().tokens(), 0);
}

#[test]
fn a_prompt_taken_mid_turn_is_the_users_words() {
    let taken = r#"{"type":"attachment","attachment":{"type":"queued_command","prompt":"<pasted_content id=\"5b21\">\nrestart them\n</pasted_content id=\"5b21\">\n\nk","commandMode":"prompt"}}"#;
    let got = Tail::default().feed(format!("{taken}\n").as_bytes());
    assert_eq!(got, [said(Role::User, "restart them\n\nk")]);
    let other =
        r#"{"type":"attachment","attachment":{"type":"edited_text_file","filename":"a.rs"}}"#;
    assert!(Tail::default()
        .feed(format!("{other}\n").as_bytes())
        .is_empty());
}
