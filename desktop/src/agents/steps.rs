//! A conversation's messages as the rows the thread draws: bubbles, replies, steps, folds.
//!
//! API: `rows(&[Message]) -> Vec<Row>`. Each `Row` has a stable `key`: `m:<index>` for a
//! user message, reply or turn's end, `th:<index>` for the "Thought for" line over a reply,
//! `t:<tool id>` for a step, `g:<first step's tool id>` for a fold.
//! Runs of two or more quiet finished tool calls fold into one line ("Read 3 files · ran 2
//! commands"); edits, failures, subagents and running calls stay steps of their own.

use valerie_proto::agents::{Message, Role, ToolKind, ToolState};
use valerie_proto::{Ask, Diff, Subagent};

use super::bubble::Note;
use super::fold::summary;
use super::live;

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub key: String,
    pub body: Body,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Body {
    User(String),
    /// The agent's words, as Markdown.
    Reply(String),
    Step(Step),
    Group {
        summary: String,
        steps: Vec<Step>,
    },
    /// A quiet line of words: "Thought for 12s", "Working · 3m".
    Quiet(String),
    /// Where a turn ended, as iter-864's reply foot: copy (`reply`), redo (`ask` back in the
    /// reply box), then "3m 12s · 4.2k tok".
    Foot {
        words: String,
        reply: String,
        ask: Option<String>,
    },
    /// The user's words the transcript doesn't hold yet: on their way, failed or queued.
    Unsent(String, Note),
    /// Another session's prompt (iter-864 peermsg): its sender, its words as Markdown.
    Peer(String, String),
    /// The question and how long it has asked ("1 min").
    Ask(Ask, String),
}

/// One tool call as its line shows it: "Ran `cargo test` · exit 101".
#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub key: String,
    pub kind: ToolKind,
    /// "Ran", "Running", or empty when the label says it all.
    pub verb: String,
    pub label: String,
    /// The label is a command, set in the mono face.
    pub mono: bool,
    /// What follows "· ", such as "exit 101" when a command failed.
    pub detail: String,
    pub state: ToolState,
    /// The whole command, shown over the output when it runs past one line.
    pub command: String,
    pub output: String,
    /// A background shell's output file on the agent's machine (`shell_out` shows its end).
    pub output_file: String,
    /// An edit's change, shown open instead of the output.
    pub diff: Option<Diff>,
    /// The subagent a Task call started, drawn as its card.
    pub subagent: Option<Subagent>,
}

/// Lines an open step's card shows at most.
pub const BODY_LINES: usize = 200;
/// The row key of the background shells folded under the working line (`zb` opens it).
pub const SHELLS: &str = "g:bg";

impl Step {
    pub(super) fn new(m: &Message, id: &str, kind: ToolKind, state: ToolState) -> Step {
        let tool = m.tool.as_ref();
        let command = tool.map(|t| t.command.as_str()).unwrap_or_default();
        let output = tool.map(|t| t.output.clone()).unwrap_or_default();
        let subagent = tool.and_then(|t| t.subagent.clone());
        // a background subagent outlives its call
        let state = match &subagent {
            Some(s) if s.running => ToolState::Running,
            _ => state,
        };
        let shell = kind == ToolKind::Execute && !command.trim().is_empty();
        let verb = match (shell, state, &subagent) {
            (_, _, Some(s)) => s.kind.as_str(),
            (false, _, _) => "",
            (true, ToolState::Running, _) => "Running",
            (true, _, _) => "Ran",
        };
        let label = if shell { command } else { m.text.as_str() };
        Step {
            key: format!("t:{id}"),
            kind,
            verb: verb.into(),
            label: label.lines().next().unwrap_or_default().trim().into(),
            mono: shell,
            detail: detail(state, &output),
            state,
            command: command.into(),
            output,
            output_file: tool.map(|t| t.output_file.clone()).unwrap_or_default(),
            diff: tool.and_then(|t| t.diff.clone()),
            subagent,
        }
    }

    /// Whether it has a body to open.
    pub fn expandable(&self) -> bool {
        let diff = self.diff.as_ref().is_some_and(|d| !d.lines.is_empty());
        let sub = self.subagent.as_ref().is_some_and(|s| !s.steps.is_empty());
        diff || sub || !self.body().is_empty()
    }

    /// The open body's lines, cut to `BODY_LINES`: a long command's lines, a blank, the output.
    pub fn body(&self) -> Vec<&str> {
        let command = self.command.trim();
        let mut lines: Vec<&str> = Vec::new();
        if command.lines().nth(1).is_some() {
            lines.extend(command.lines());
        }
        let output = self.output.trim_end();
        if !output.is_empty() {
            if !lines.is_empty() {
                lines.push("");
            }
            lines.extend(output.lines());
        }
        lines.truncate(BODY_LINES);
        lines
    }

    fn foldable(&self) -> bool {
        let plain = self.diff.is_none() && self.subagent.is_none();
        plain && self.state == ToolState::Done && self.kind != ToolKind::Edit
    }
}

/// "exit 101" for a failed command (Claude Code starts its result with "Exit code 101").
fn detail(state: ToolState, output: &str) -> String {
    match state {
        ToolState::Failed => {}
        ToolState::Cancelled => return "cancelled".into(),
        _ => return String::new(),
    }
    let first = output.lines().next().unwrap_or_default();
    match first.strip_prefix("Exit code ") {
        Some(code) => format!("exit {}", code.trim()),
        None => "failed".into(),
    }
}

/// A turn's foot: the reply it ended on and the question that asked it, from `before`.
pub(super) fn foot(before: &[Message], words: String) -> Body {
    let last = |role: Role| before.iter().rev().find(|m| m.role == role);
    let reply = last(Role::Assistant);
    // no turn record: the reply's time into its turn, from the transcript's times (iter-864)
    let took = reply.filter(|m| words.is_empty() && m.turn_ms > 0);
    Body::Foot {
        words: took.map_or(words, |m| live::took(m.turn_ms)),
        reply: reply.map(|m| m.text.clone()).unwrap_or_default(),
        ask: last(Role::User).map(|m| m.text.clone()),
    }
}

/// The rows of a conversation, top to bottom.
pub fn rows(messages: &[Message]) -> Vec<Row> {
    let mut out = Vec::new();
    let mut run: Vec<Step> = Vec::new();
    for (i, m) in messages.iter().enumerate() {
        let body = match (m.role, &m.tool) {
            (Role::Tool, Some(t)) => {
                let step = Step::new(m, &t.id, t.kind, t.state);
                if step.foldable() {
                    run.push(step);
                    continue;
                }
                Body::Step(step)
            }
            (Role::Tool, None) => Body::Step(Step::new(
                m,
                &i.to_string(),
                ToolKind::Other,
                ToolState::Done,
            )),
            (Role::User, _) if !m.from.is_empty() => Body::Peer(m.from.clone(), m.text.clone()),
            (Role::User, _) => Body::User(m.text.clone()),
            (Role::Assistant, _) => Body::Reply(m.text.clone()),
            (Role::Turn, _) => match &m.turn {
                Some(turn) => foot(&messages[..i], live::worked(turn)),
                None => continue,
            },
        };
        flush(&mut run, &mut out);
        // A reply the user answered ended its turn: its foot (iter-864), when no turn record did.
        if m.role == Role::User && i > 0 && messages[i - 1].role == Role::Assistant {
            let body = foot(&messages[..i], String::new());
            out.push(Row {
                key: format!("ft:{i}"),
                body,
            });
        }
        let key = match &body {
            Body::Step(s) => s.key.clone(),
            _ => format!("m:{i}"),
        };
        out.push(Row { key, body });
        // the turn's thinking, all of it, as its first step line (iter-864 add_thoughts)
        let turn = messages[i + 1..]
            .iter()
            .take_while(|n| n.role != Role::User);
        let thought =
            (m.role == Role::User).then(|| live::thought(turn.map(|n| n.thought_ms).sum()));
        if let Some(words) = thought.flatten() {
            out.push(Row {
                key: format!("th:{i}"),
                body: Body::Quiet(words),
            });
        }
    }
    flush(&mut run, &mut out);
    out
}

fn flush(run: &mut Vec<Step>, out: &mut Vec<Row>) {
    let steps = std::mem::take(run);
    match <[Step; 1]>::try_from(steps) {
        Ok([one]) => out.push(Row {
            key: one.key.clone(),
            body: Body::Step(one),
        }),
        Err(steps) if steps.is_empty() => {}
        Err(steps) => out.push(Row {
            key: format!("g:{}", steps[0].key.trim_start_matches("t:")),
            body: Body::Group {
                summary: summary(&steps),
                steps,
            },
        }),
    }
}

#[cfg(test)]
#[path = "steps_tests.rs"]
mod tests;
