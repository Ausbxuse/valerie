//! Claude Code's interrupts: its `[Request interrupted by user…]` markers, and the calls an
//! interrupt or a turn's end leaves without a result, settled as cancelled.

use serde_json::Value;
use valerie_proto::ToolState;

use super::transcript::Entry;

const MARK: &str = "[Request interrupted by user";

/// The main thread's calls still running: Claude Code writes no result for a call stopped
/// mid-run, so without this its step would spin forever.
#[derive(Default)]
pub struct Open(Vec<String>);

impl Open {
    /// Settles every open call when `line` interrupts or ends the turn, then notes the calls the
    /// line's `entries` start and the results that end them (a background shell's "running"
    /// result too: it runs on past the turn, ended by its own notification).
    pub fn track(&mut self, line: &Value, mut entries: Vec<Entry>) -> Vec<Entry> {
        if line["isSidechain"] == true {
            return entries;
        }
        if interrupts(line) {
            let stopped = self
                .0
                .drain(..)
                .map(|id| Entry::Result(id, ToolState::Cancelled, String::new()));
            entries.splice(0..0, stopped);
        }
        for entry in &entries {
            match entry {
                Entry::Said(m) => self.0.extend(m.tool.as_ref().map(|t| t.id.clone())),
                Entry::Result(id, ..) => self.0.retain(|open| open != id),
                Entry::Queue(_) | Entry::Tokens(_) => {}
            }
        }
        entries
    }
}

/// A user line carrying the interrupt marker, or the `turn_duration` line that ends a turn.
fn interrupts(line: &Value) -> bool {
    let content = &line["message"]["content"];
    let marked = |text: &str| text.trim_start().starts_with(MARK);
    match line["type"].as_str() {
        Some("user") => {
            content.as_str().is_some_and(marked)
                || content.as_array().is_some_and(|blocks| {
                    blocks
                        .iter()
                        .any(|b| b["type"] == "text" && b["text"].as_str().is_some_and(marked))
                })
        }
        Some("system") => line["subtype"] == "turn_duration",
        _ => false,
    }
}

/// The text without its leading markers: they are Claude Code's, not the user's words (a
/// message that was only a marker becomes empty, so no bubble).
pub fn strip(text: &str) -> &str {
    let mut rest = text;
    while let Some(after) = rest.strip_prefix(MARK) {
        let Some(end) = after.find(']') else { break };
        rest = after[end + 1..].trim_start();
    }
    rest
}

#[cfg(test)]
mod tests {
    use crate::agents::transcript::{conversation, Tail};
    use valerie_proto::ToolState;

    /// Real line shapes (Claude Code 2.1): a Bash call stopped by Escape gets no result, only the
    /// marker; a parallel call that did finish keeps its result; a background shell runs on.
    const CALLS: &str = r#"{"type":"assistant","isSidechain":false,"uuid":"a1","message":{"model":"claude-opus-5-5","id":"msg_1","type":"message","role":"assistant","content":[{"type":"tool_use","id":"toolu_run","name":"Bash","input":{"command":"cargo test","description":"Run the tests"}},{"type":"tool_use","id":"toolu_read","name":"Read","input":{"file_path":"/x/a.rs"}},{"type":"tool_use","id":"toolu_bg","name":"Bash","input":{"command":"sleep 99","description":"Wait","run_in_background":true}}]}}"#;
    const READ: &str = r#"{"type":"user","isSidechain":false,"uuid":"u1","parentUuid":"a1","message":{"role":"user","content":[{"tool_use_id":"toolu_read","type":"tool_result","content":"fn a() {}","is_error":false}]}}"#;
    const BG: &str = r#"{"type":"user","isSidechain":false,"uuid":"u2","parentUuid":"u1","message":{"role":"user","content":[{"tool_use_id":"toolu_bg","type":"tool_result","content":"Command running in background with ID: b1. Output is being written to: /tmp/b1.output","is_error":false}]}}"#;
    const BLOCK: &str = r#"{"type":"user","isSidechain":false,"uuid":"u3","parentUuid":"u2","interruptedMessageId":"msg_1","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#;
    const PLAIN: &str = r#"{"type":"user","uuid":"u3","parentUuid":"u2","message":{"content":"[Request interrupted by user]"}}"#;
    const END: &str = r#"{"type":"system","subtype":"turn_duration","durationMs":7000,"uuid":"s1","parentUuid":"u2"}"#;

    fn states(lines: &[&str]) -> Vec<ToolState> {
        let text: String = lines.iter().map(|l| format!("{l}\n")).collect();
        let (_, entries) = Tail::whole(text.as_bytes());
        let tools = conversation(entries).into_iter().filter_map(|m| m.tool);
        tools.map(|t| t.state).collect()
    }

    #[test]
    fn an_interrupt_or_turn_end_stops_the_calls_still_running() {
        use ToolState::{Cancelled, Done, Running};
        let check: [(&[&str], [ToolState; 3]); 4] = [
            (&[CALLS, READ, BG], [Running, Done, Running]),
            (&[CALLS, READ, BG, BLOCK], [Cancelled, Done, Running]),
            (&[CALLS, READ, BG, PLAIN], [Cancelled, Done, Running]),
            (&[CALLS, READ, BG, END], [Cancelled, Done, Running]),
        ];
        for (lines, want) in check {
            assert_eq!(states(lines), want, "{}", lines.len());
        }
    }

    #[test]
    fn live_lines_settle_the_stopped_call() {
        let mut tail = Tail::default();
        tail.feed(format!("{CALLS}\n{READ}\n{BG}\n").as_bytes());
        let got = tail.feed(format!("{PLAIN}\n").as_bytes());
        let ids: Vec<_> = got
            .iter()
            .filter_map(|e| match e {
                crate::agents::transcript::Entry::Result(id, state, _) => {
                    Some((id.as_str(), *state))
                }
                _ => None,
            })
            .collect();
        assert_eq!(ids, [("toolu_run", ToolState::Cancelled)]);
    }

    #[test]
    fn markers_are_stripped() {
        assert_eq!(super::strip("[Request interrupted by user]"), "");
        assert_eq!(
            super::strip("[Request interrupted by user for tool use]\nno, X"),
            "no, X"
        );
    }
}
