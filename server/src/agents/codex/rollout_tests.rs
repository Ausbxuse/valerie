//! Tests of reading a rollout: a turn as messages, the turn in progress, a line cut in two.

use valerie_proto::{Role, ToolKind};

use super::*;

/// A turn as Codex 0.164 writes it (record shapes from real rollouts, text made up).
const TURN: &str = r#"{"timestamp":"2026-12-14T10:00:00.000Z","type":"session_meta","payload":{"id":"t1","cwd":"/w"}}
{"timestamp":"2026-12-14T10:00:00.100Z","type":"event_msg","payload":{"type":"task_started","turn_id":"turn1","started_at":1797242400,"model_context_window":258400}}
{"timestamp":"2026-12-14T10:00:00.100Z","type":"turn_context","payload":{"turn_id":"turn1","cwd":"/w","model":"gpt-6.1-sol","effort":"high"}}
{"timestamp":"2026-12-14T10:00:00.200Z","type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"Make it settle"}]}}
{"timestamp":"2026-12-14T10:00:00.200Z","type":"event_msg","payload":{"type":"item_completed","thread_id":"t1","turn_id":"turn1","item":{"type":"UserMessage","id":"u1","content":[{"type":"text","text":"Make it settle","text_elements":[]}]},"started_at_ms":1797242400200,"completed_at_ms":1797242400200}}
{"timestamp":"2026-12-14T10:00:02.000Z","type":"event_msg","payload":{"type":"item_completed","thread_id":"t1","turn_id":"turn1","item":{"type":"Reasoning","id":"rs_1"},"started_at_ms":1797242400300,"completed_at_ms":1797242402300}}
{"timestamp":"2026-12-14T10:00:02.100Z","type":"response_item","payload":{"type":"function_call","name":"update_plan","arguments":"{\"plan\":[{\"step\":\"Damp the speed\",\"status\":\"in_progress\"}]}","call_id":"call_p"}}
{"timestamp":"2026-12-14T10:00:03.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":5000},"last_token_usage":{"output_tokens":120}}}}
{"timestamp":"2026-12-14T10:00:03.000Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"total_tokens":5000},"last_token_usage":{"output_tokens":120}}}}
{"timestamp":"2026-12-14T10:00:04.000Z","type":"event_msg","payload":{"type":"item_completed","thread_id":"t1","turn_id":"turn1","item":{"type":"AgentMessage","id":"m1","content":[{"type":"Text","text":"It settles in 12 frames."}],"phase":"final_answer"},"started_at_ms":1797242403000,"completed_at_ms":1797242404000}}
"#;
const END: &str = r#"{"timestamp":"2026-12-14T10:00:05.000Z","type":"event_msg","payload":{"type":"task_complete","turn_id":"turn1","duration_ms":4900,"last_agent_message":"It settles in 12 frames."}}
"#;

fn said(entries: &[Entry]) -> Vec<(Role, String)> {
    entries
        .iter()
        .filter_map(|e| match e {
            Entry::Said(m) => Some((m.role, m.text.clone())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_turn_reads_as_messages() {
    let (mut rollout, entries) = Rollout::whole(TURN.as_bytes());
    let got = said(&entries);
    assert_eq!(got[0], (Role::User, "Make it settle".into()));
    assert_eq!(got[1], (Role::Tool, "Updated the plan".into()));
    assert_eq!(got[2], (Role::Assistant, "It settles in 12 frames.".into()));
    let Some(Entry::Said(reply)) = entries.iter().rfind(|e| matches!(e, Entry::Said(_))) else {
        panic!("no reply")
    };
    assert_eq!(
        (reply.thought_ms, reply.model.as_str()),
        (2000, "gpt-6.1-sol")
    );
    let Some(Entry::Said(plan)) = entries
        .iter()
        .find(|e| matches!(e, Entry::Said(m) if m.role == Role::Tool))
    else {
        panic!("no plan")
    };
    assert_eq!(plan.tool.as_ref().unwrap().kind, ToolKind::Think);
    assert_eq!(plan.tool.as_ref().unwrap().plan.len(), 1);
    assert_eq!(
        (rollout.busy_since(), rollout.tokens()),
        (Some(1_797_242_400_000), 120)
    );

    let end = rollout.feed(END.as_bytes());
    let Some(Entry::Said(turn)) = end.first() else {
        panic!("no turn")
    };
    assert_eq!(
        turn.turn,
        Some(valerie_proto::Turn {
            ms: 4900,
            tokens: 120,
            end_ms: 1_797_242_405_000,
        })
    );
    assert_eq!(rollout.busy_since(), None);
}

#[test]
fn an_unfinished_line_waits() {
    let (head, tail) = END.split_at(30);
    let mut rollout = Rollout::default();
    assert!(rollout.feed(head.as_bytes()).is_empty());
    assert_eq!(rollout.feed(tail.as_bytes()).len(), 1);
    assert_eq!(rollout.offset, END.len() as u64);
}

#[test]
fn a_compaction_is_skipped_and_leaves_no_room_behind() {
    let long = "x".repeat(4 * LINE);
    let compacted =
        format!(r#"{{"timestamp":"t","type":"compacted","payload":{{"message":"{long}"}}}}"#);
    let mut rollout = Rollout::default();
    assert!(rollout.feed(&compacted.as_bytes()[..3 * LINE]).is_empty());
    assert!(rollout.feed(&compacted.as_bytes()[3 * LINE..]).is_empty());
    let entries = rollout.feed(format!("\n{TURN}").as_bytes());
    assert_eq!(said(&entries), said(&Rollout::whole(TURN.as_bytes()).1));
    assert_eq!(rollout.offset as usize, compacted.len() + 1 + TURN.len());
    assert!(rollout.partial.capacity() <= LINE);
    assert!(parsed(compacted.as_bytes()).is_none());
}
