//! Turn facts from the transcript: the output tokens a turn spends (each assistant message
//! counted once, though every block of it repeats its usage), how long the agent thought
//! before a message and how far into its turn a message is, both from the lines' timestamps
//! as iter-864's hub read them (steps.py claude_turn), and the turn's end (`system`
//! `turn_duration` lines).

use serde_json::Value;
use valerie_proto::{Message, Role, Turn};

#[derive(Default)]
pub struct Turns {
    /// Tokens of this turn's earlier messages.
    before: u64,
    /// The assistant message being written, and its tokens so far.
    message: String,
    tokens: u64,
    /// Thinking not yet shown: it goes on the next message.
    thought_ms: u64,
    /// When the turn's prompt was written and the last line before this one (epoch ms).
    started: Option<i64>,
    at: Option<i64>,
    /// The turn has had a thinking block, or an output (text or a call) already.
    thought: bool,
    answered: bool,
}

/// A line's `timestamp` (ISO 8601) in epoch ms.
fn stamp(line: &Value) -> Option<i64> {
    let at = chrono::DateTime::parse_from_rfc3339(line["timestamp"].as_str()?).ok()?;
    Some(at.timestamp_millis())
}

/// The ms from `a` to `b`, when both are known.
fn gap(a: Option<i64>, b: Option<i64>) -> Option<u64> {
    Some(b?.saturating_sub(a?).max(0) as u64)
}

/// A user line that opens a turn: typed words or a picture, not a tool's result, an interrupt
/// notice or a compaction's summary (iter-864 claude_prompt).
fn prompt(line: &Value) -> bool {
    let content = &line["message"]["content"];
    let stopped = |t: &str| t.starts_with("[Request interrupted by user");
    if line["isMeta"] == true || line["isCompactSummary"] == true {
        return false;
    }
    if let Some(text) = content.as_str() {
        return !text.trim().is_empty() && !stopped(text);
    }
    let parts = content.as_array().map(Vec::as_slice).unwrap_or_default();
    let kind = |k: &str| parts.iter().any(|p| p["type"] == k);
    let texts: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
    !kind("tool_result")
        && (kind("image") || texts.iter().any(|t| !t.trim().is_empty() && !stopped(t)))
}

impl Turns {
    /// When the last prompt or assistant line was written (epoch ms): a question's ask, the
    /// call it waits on.
    pub fn at_ms(&self) -> Option<u64> {
        self.at.map(|at| at.max(0) as u64)
    }

    /// Output tokens spent so far in the turn in progress.
    pub fn tokens(&self) -> u64 {
        self.before + self.tokens
    }

    /// A user line, passed on: a prompt opens a turn.
    pub fn user<'a>(&mut self, line: &'a Value) -> &'a Value {
        let at = stamp(line);
        if prompt(line) {
            (self.started, self.thought, self.answered) = (at, false, false);
            self.thought_ms = 0;
        }
        self.at = at.or(self.at);
        line
    }

    /// Thinking before an assistant line, as iter-864: a thinking block adds the wait since the
    /// line before it; a turn's first output with no thinking before it, the wait since its
    /// prompt. Claude Code's own `thinkingDurationMs` where the lines carry no times.
    fn think(&mut self, line: &Value) {
        let at = stamp(line);
        let parts = line["message"]["content"].as_array().map(Vec::as_slice);
        let has = |k: &[&str]| {
            parts
                .unwrap_or_default()
                .iter()
                .any(|p| k.contains(&p["type"].as_str().unwrap_or("")))
        };
        let stated = line["thinkingDurationMs"].as_u64();
        if has(&["thinking", "redacted_thinking"]) {
            self.thought = true;
            self.thought_ms += gap(self.at, at).or(stated).unwrap_or(0);
        } else if has(&["text", "tool_use"]) && !self.thought && !self.answered {
            self.thought_ms += gap(self.started, at).or(stated).unwrap_or(0);
        } else {
            self.thought_ms += stated.unwrap_or(0);
        }
        if has(&["text", "tool_use"]) {
            self.answered = true;
        }
        self.at = at.or(self.at);
    }

    /// Counts an assistant line; the turn's tokens when they changed.
    pub fn assistant(&mut self, line: &Value) -> Option<u64> {
        self.think(line);
        let message = &line["message"];
        let tokens = message["usage"]["output_tokens"].as_u64()?;
        let id = message["id"].as_str().unwrap_or("");
        let total = self.tokens();
        if id != self.message {
            self.before += self.tokens;
            self.message = id.to_owned();
            self.tokens = 0;
        }
        self.tokens = self.tokens.max(tokens);
        (self.tokens() != total).then(|| self.tokens())
    }

    /// Puts the thinking since the last message on this one, and how far into its turn it is.
    pub fn mark(&mut self, message: &mut Message) {
        message.thought_ms = std::mem::take(&mut self.thought_ms);
        message.turn_ms = gap(self.started, self.at).unwrap_or(0);
    }

    /// A `turn_duration` line ends the turn: its facts as a `Turn` message.
    pub fn system(&mut self, line: &Value) -> Option<Message> {
        if line["subtype"] != "turn_duration" {
            return None;
        }
        let turn = Turn {
            ms: line["durationMs"].as_u64().unwrap_or(0),
            tokens: self.tokens(),
            end_ms: stamp(line).map_or(0, |t| t.max(0) as u64),
        };
        *self = Turns {
            at: self.at,
            ..Turns::default()
        };
        Some(Message {
            role: Role::Turn,
            turn: Some(turn),
            ..Message::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn block(id: &str, tokens: u64, thought: u64) -> Value {
        json!({"type":"assistant","thinkingDurationMs":thought,
            "message":{"id":id,"usage":{"output_tokens":tokens}}})
    }

    #[test]
    fn a_turn_counts_each_message_once() {
        let mut turns = Turns::default();
        let check = [
            (block("m1", 10, 1200), Some(10)),
            (block("m1", 10, 0), None),
            (block("m1", 30, 0), Some(30)),
            (block("m2", 5, 0), Some(35)),
        ];
        for (line, want) in check {
            assert_eq!(turns.assistant(&line), want, "{line}");
        }
        let mut reply = Message::default();
        turns.mark(&mut reply);
        assert_eq!(reply.thought_ms, 1200);
        let end = json!({"type":"system","subtype":"turn_duration","durationMs":4000});
        let turn = turns.system(&end).unwrap().turn.unwrap();
        assert_eq!((turn.ms, turn.tokens), (4000, 35));
        assert_eq!(turns.tokens(), 0);
        assert_eq!(turns.system(&json!({"subtype":"stop_hook_summary"})), None);
    }

    fn at(secs: u32, line: Value) -> Value {
        let mut line = line;
        line["timestamp"] = format!("2026-12-15T10:00:{secs:02}.000Z").into();
        line
    }

    /// iter-864's rule from the lines' times: a thinking block adds the wait before it; a
    /// turn's first output with none before it, the wait since the prompt; each reply how far
    /// into its turn it was written.
    #[test]
    fn times_come_from_the_lines_timestamps() {
        let prompt = |t| at(t, json!({"type":"user","message":{"content":"go"}}));
        let said = |t, kind: &str| {
            at(
                t,
                json!({"type":"assistant","message":{"content":[{"type":kind}]}}),
            )
        };
        let result = at(
            9,
            json!({"type":"user","message":{"content":[{"type":"tool_result"}]}}),
        );
        let mut turns = Turns::default();
        let mut reply = Message::default();
        turns.user(&prompt(0));
        turns.assistant(&said(3, "thinking"));
        turns.assistant(&said(4, "text"));
        turns.user(&result);
        turns.assistant(&said(11, "thinking"));
        turns.assistant(&said(12, "tool_use"));
        turns.mark(&mut reply);
        assert_eq!((reply.thought_ms, reply.turn_ms), (5000, 12_000));
        // no thinking: the wait to the first output; later outputs add nothing
        turns.user(&prompt(20));
        turns.assistant(&said(22, "text"));
        turns.assistant(&said(25, "tool_use"));
        turns.mark(&mut reply);
        assert_eq!((reply.thought_ms, reply.turn_ms), (2000, 5000));
    }
}
