//! An agent's transcript (`~/.claude/projects/<cwd>/<session>.jsonl`) as messages: `Tail` turns
//! the bytes appended since last time into entries, holding back an unfinished last line.

use serde_json::Value;
use valerie_proto::{Message, Role, ToolState};

use super::background;
use super::branch::Tree;
use super::interrupt::{self, Open};
use super::queue::Queue;
use super::tools;
use super::turns::Turns;
#[path = "peer.rs"]
mod peer;
pub use peer::{tagged, unwrap_pasted};

/// Nearly every entry is `Said`, so the smaller variants waste little.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq)]
pub enum Entry {
    Said(Message),
    /// A tool call ended: its id, how, and its output.
    Result(String, ToolState, String),
    /// The prompts queued now (typed while the agent was busy), after an operation changed them.
    Queue(Vec<String>),
    /// Output tokens spent so far in the turn in progress, after they grew.
    Tokens(u64),
}

#[derive(Default)]
pub struct Tail {
    /// How many bytes of the file have been fed.
    pub offset: u64,
    partial: Vec<u8>,
    turns: Turns,
    queue: Queue,
    pub(super) tree: Tree,
    open: Open,
    /// A rewind forked the conversation since the last rebuild: what is shown is stale.
    forked: bool,
    /// Read from the middle of the file (`recent`): a prompt may answer a line it never saw.
    pub(super) partway: bool,
}

impl Tail {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Entry> {
        let lines = self.lines(bytes);
        lines
            .iter()
            .flat_map(|line| {
                self.place(line);
                let entries = self.entries(line);
                self.open.track(line, entries)
            })
            .collect()
    }

    /// A whole transcript: only the active branch's lines (`branch`) become entries.
    pub fn whole(bytes: &[u8]) -> (Tail, Vec<Entry>) {
        let mut tail = Tail::default();
        let lines = tail.lines(bytes);
        lines.iter().for_each(|line| tail.place(line));
        tail.forked = false;
        let gone = tail.tree.abandoned();
        let shown = |line: &&Value| line["uuid"].as_str().is_none_or(|u| !gone.contains(u));
        let entries = lines
            .iter()
            .filter(shown)
            .flat_map(|line| {
                let entries = tail.entries(line);
                tail.open.track(line, entries)
            })
            .collect();
        (tail, entries)
    }

    /// Whether a rewind forked the conversation since `whole` built it.
    pub fn forked(&self) -> bool {
        self.forked
    }

    /// The complete lines among the bytes fed so far, holding back an unfinished last one.
    fn lines(&mut self, bytes: &[u8]) -> Vec<Value> {
        self.offset += bytes.len() as u64;
        complete_lines(&mut self.partial, bytes)
    }

    /// Places the line in the conversation's tree; a prompt hung off an earlier line forks it.
    fn place(&mut self, line: &Value) {
        let Some(uuid) = line["uuid"].as_str() else {
            return;
        };
        if line["isSidechain"] == true {
            return;
        }
        let user = line["type"] == "user" && !unspoken(line);
        let content = &line["message"]["content"];
        let result = content
            .as_array()
            .is_some_and(|b| b.iter().any(|b| b["type"] == "tool_result"));
        let parent = line["parentUuid"].as_str();
        let parent = parent.or(line["logicalParentUuid"].as_str());
        self.forked |= self.tree.add(uuid, parent, user && !result);
        self.forked |= self.partway && self.tree.lost();
    }

    /// The prompts queued now.
    pub fn queued(&self) -> Vec<String> {
        self.queue.shown()
    }

    /// The turn in progress: its tokens, the time of its last line.
    pub fn turns(&self) -> &Turns {
        &self.turns
    }

    /// One line holds a user prompt, one block of an assistant turn, a queue operation, or the
    /// end of a turn.
    fn entries(&mut self, line: &Value) -> Vec<Entry> {
        match line["type"].as_str() {
            Some("user") if !unspoken(line) => blocks(Role::User, self.turns.user(line)),
            Some("assistant") => {
                let tokens = self.turns.assistant(line).map(Entry::Tokens);
                let mut said = blocks(Role::Assistant, line);
                if let Some(Entry::Said(first)) = said.first_mut() {
                    self.turns.mark(first);
                    let model = line["message"]["model"].as_str().unwrap_or("");
                    if !model.starts_with('<') {
                        first.model = model.to_owned();
                    }
                }
                said.extend(tokens);
                said
            }
            Some("queue-operation") => self
                .queue
                .apply(line)
                .map(Entry::Queue)
                .into_iter()
                .chain(background::ended(line))
                .collect(),
            // a prompt typed while the agent worked, taken mid-turn: the user's words all the same
            Some("attachment") if line["attachment"]["type"] == "queued_command" => {
                let prompt = line["attachment"]["prompt"].as_str().unwrap_or_default();
                written(Role::User, prompt).into_iter().collect()
            }
            Some("system") => self
                .turns
                .system(line)
                .map(Entry::Said)
                .into_iter()
                .collect(),
            _ => Vec::new(),
        }
    }
}

/// A user line Claude Code wrote itself: a caveat, or the summary a compaction starts from
/// (which carries `isCompactSummary` alone, without `isMeta`).
pub fn unspoken(line: &Value) -> bool {
    line["isMeta"] == true || line["isCompactSummary"] == true
}

/// The JSON lines completed by `bytes`, appended to what `partial` held back; an unfinished
/// last line stays in `partial`.
fn complete_lines(partial: &mut Vec<u8>, bytes: &[u8]) -> Vec<Value> {
    partial.extend_from_slice(bytes);
    let Some(end) = partial.iter().rposition(|&b| b == b'\n') else {
        return Vec::new();
    };
    let rest = partial.split_off(end + 1);
    let complete = std::mem::replace(partial, rest);
    complete
        .split(|&b| b == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .collect()
}

/// The conversation these entries make, each tool call settled by its result.
pub fn conversation(entries: Vec<Entry>) -> Vec<Message> {
    let mut messages = Vec::new();
    let mut results = Vec::new();
    for entry in entries {
        match entry {
            Entry::Said(m) => messages.push(m),
            Entry::Result(id, state, output) => results.push((id, state, output)),
            Entry::Queue(_) | Entry::Tokens(_) => {}
        }
    }
    tools::settle(&mut messages, &results);
    messages
}

/// A user or assistant line's text, tool calls and tool results.
fn blocks(role: Role, line: &Value) -> Vec<Entry> {
    let content = &line["message"]["content"];
    if let Some(text) = content.as_str() {
        return written(role, text).into_iter().collect();
    }
    let blocks = content.as_array().map(Vec::as_slice).unwrap_or_default();
    blocks
        .iter()
        .filter_map(|block| match block["type"].as_str() {
            Some("text") => written(role, block["text"].as_str()?),
            Some("tool_use") => Some(Entry::Said(tools::call(block))),
            Some("tool_result") => {
                tools::result(block).map(|(id, state, out)| Entry::Result(id, state, out))
            }
            _ => None,
        })
        .collect()
}

/// Text the user, agent or another session wrote (`peer::said`).
fn written(role: Role, text: &str) -> Option<Entry> {
    peer::said(role, interrupt::strip(text.trim())).map(Entry::Said)
}

#[cfg(test)]
#[path = "transcript_tests.rs"]
mod tests;
