//! A Codex rollout (`~/.codex/sessions/…/rollout-*.jsonl`) as transcript entries: `Rollout`
//! turns appended bytes into the same entries Claude Code's transcript gives, and keeps the
//! turn in progress (busy since when, tokens spent).

use std::borrow::Cow;
use std::io::BufRead;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;
use valerie_proto::{Message, Role, Tool, ToolKind, ToolState, Turn};

use super::items;
use crate::agents::follow::open_at;
use crate::agents::plan;
use crate::agents::transcript::Entry;

/// The most room kept for an unfinished line once it is read.
const LINE: usize = 1 << 20;

/// A line's type alone: the rest is skipped, not built.
#[derive(Deserialize)]
struct Kind<'a> {
    #[serde(borrow, rename = "type")]
    kind: Cow<'a, str>,
}

#[derive(Default)]
pub struct Rollout {
    /// How many bytes of the file have been fed.
    pub offset: u64,
    partial: Vec<u8>,
    /// The turn in progress: when it started (ms since the epoch); `None` while idle.
    started_ms: Option<u64>,
    /// Output tokens spent in the turn in progress, and the last total seen (repeats skipped).
    tokens: u64,
    total: u64,
    /// Thinking not yet shown: it goes on the next message.
    thought_ms: u64,
    model: String,
}

impl Rollout {
    /// What was written to `path` since it was last read, a line at a time.
    pub fn read_on(&mut self, path: &Path, each: impl FnMut(Entry)) {
        if let Some(file) = open_at(path, self.offset) {
            self.read(file, each);
        }
    }

    fn read(&mut self, mut from: impl BufRead, mut each: impl FnMut(Entry)) {
        loop {
            let had = self.partial.len();
            // A failed read keeps what it got, so that is what counts.
            let _ = from.read_until(b'\n', &mut self.partial);
            self.offset += (self.partial.len() - had) as u64;
            if !self.partial.ends_with(b"\n") {
                break; // the end, or a line still being written
            }
            if let Some(line) = parsed(&self.partial) {
                self.entries(&line).into_iter().for_each(&mut each);
            }
            self.partial.clear();
            self.partial.shrink_to(LINE);
        }
    }

    #[cfg(test)]
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Entry> {
        let mut out = Vec::new();
        self.read(bytes, |e| out.push(e));
        out
    }

    /// A whole rollout read from its start.
    #[cfg(test)]
    pub fn whole(bytes: &[u8]) -> (Rollout, Vec<Entry>) {
        let mut rollout = Rollout::default();
        let entries = rollout.feed(bytes);
        (rollout, entries)
    }

    /// When the turn in progress started; `None` while idle.
    pub fn busy_since(&self) -> Option<u64> {
        self.started_ms
    }

    pub fn tokens(&self) -> u64 {
        self.tokens
    }

    fn entries(&mut self, line: &Value) -> Vec<Entry> {
        let payload = &line["payload"];
        match (line["type"].as_str(), payload["type"].as_str()) {
            (Some("event_msg"), Some(kind)) => self.event(kind, payload, line),
            (Some("turn_context"), _) => {
                self.model = payload["model"].as_str().unwrap_or("").to_owned();
                Vec::new()
            }
            (Some("response_item"), Some("function_call")) => plan_call(payload),
            _ => Vec::new(),
        }
    }

    fn event(&mut self, kind: &str, payload: &Value, line: &Value) -> Vec<Entry> {
        match kind {
            "task_started" => {
                let secs = payload["started_at"].as_u64().map(|s| s * 1000);
                self.started_ms = secs.or_else(|| stamp_ms(line)).or(Some(0));
                (self.tokens, self.thought_ms) = (0, 0);
                Vec::new()
            }
            "task_complete" => {
                let turn = Turn {
                    ms: payload["duration_ms"].as_u64().unwrap_or(0),
                    tokens: self.tokens,
                    end_ms: stamp_ms(line).unwrap_or(0),
                };
                self.started_ms = None;
                vec![Entry::Said(Message {
                    role: Role::Turn,
                    turn: Some(turn),
                    ..Message::default()
                })]
            }
            "turn_aborted" => {
                self.started_ms = None;
                Vec::new()
            }
            "token_count" => self
                .counted(payload)
                .map(Entry::Tokens)
                .into_iter()
                .collect(),
            "item_completed" => {
                self.thought_ms += items::thought_ms(payload);
                let Some(mut message) = items::message(&payload["item"]) else {
                    return Vec::new();
                };
                if message.role == Role::Assistant {
                    message.thought_ms = std::mem::take(&mut self.thought_ms);
                    message.model.clone_from(&self.model);
                }
                vec![Entry::Said(message)]
            }
            _ => Vec::new(),
        }
    }

    /// A `token_count` event adds its last request's output; a repeated total adds nothing.
    fn counted(&mut self, payload: &Value) -> Option<u64> {
        let info = &payload["info"];
        let total = info["total_token_usage"]["total_tokens"].as_u64()?;
        if total == self.total {
            return None;
        }
        self.total = total;
        let last = info["last_token_usage"]["output_tokens"]
            .as_u64()
            .unwrap_or(0);
        self.tokens += last;
        self.started_ms.is_some().then_some(self.tokens)
    }
}

/// The line, when it is of a type `entries` reads. Codex writes its whole history again at each
/// compaction, tens of MB in one line: those are never built.
fn parsed(line: &[u8]) -> Option<Value> {
    let Kind { kind } = serde_json::from_slice(line).ok()?;
    matches!(&*kind, "event_msg" | "turn_context" | "response_item")
        .then(|| serde_json::from_slice(line).ok())
        .flatten()
}

/// An `update_plan` call: the plan it sets, as a finished step.
fn plan_call(payload: &Value) -> Vec<Entry> {
    if payload["name"] != "update_plan" {
        return Vec::new();
    }
    let args = payload["arguments"].as_str().unwrap_or("{}");
    let input: Value = serde_json::from_str(args).unwrap_or_default();
    let tool = Tool {
        id: payload["call_id"].as_str().unwrap_or("").to_owned(),
        kind: ToolKind::Think,
        state: ToolState::Done,
        plan: plan::of(&input),
        ..Tool::default()
    };
    vec![Entry::Said(Message {
        role: Role::Tool,
        text: "Updated the plan".to_owned(),
        tool: Some(tool),
        ..Message::default()
    })]
}

/// The line's `timestamp` ("2026-08-19T23:29:18.764Z") in ms since the epoch.
fn stamp_ms(line: &Value) -> Option<u64> {
    let at = chrono::DateTime::parse_from_rfc3339(line["timestamp"].as_str()?).ok()?;
    u64::try_from(at.timestamp_millis()).ok()
}

#[cfg(test)]
#[path = "rollout_tests.rs"]
mod tests;
