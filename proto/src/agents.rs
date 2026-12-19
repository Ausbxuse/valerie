//! The agents feature's wire types: a running Claude Code agent and its conversation.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Agent {
    /// The machine it runs on ("hub1", "gpu-001"); with `pid`, its identity.
    #[serde(default)]
    pub host: String,
    pub pid: u32,
    pub name: String,
    pub cwd: String,
    pub status: Status,
    /// Its last few messages, oldest first, read from its transcript as its list entry changes:
    /// what a card shows of an agent not opened this run.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub last: Vec<Message>,
}

impl Agent {
    pub fn id(&self) -> AgentId {
        AgentId {
            host: self.host.clone(),
            pid: self.pid,
        }
    }
}

/// An agent's identity across machines: pids repeat from one host to the next.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct AgentId {
    pub host: String,
    pub pid: u32,
}

impl AgentId {
    /// `path`, one of this agent's routes (`routes::stream(pid)`), on its machine.
    pub fn route(&self, path: &str) -> String {
        crate::routes::on(&self.host, path)
    }
}

impl std::fmt::Display for AgentId {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}/{}", self.host, self.pid)
    }
}

/// A machine whose agents the hub serves, and whether its server answers.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Host {
    pub name: String,
    pub up: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Idle,
    Busy,
    /// Asking the user something (a permission or a question).
    Waiting,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Message {
    pub role: Role,
    /// What was said; for a tool call, its label ("Read src/main.rs"); empty for a `Turn`.
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool: Option<Tool>,
    /// How long the agent thought just before this message, in ms ("Thought for 12s"); 0 when
    /// it didn't think.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub thought_ms: u64,
    /// How far into its turn an assistant message was written, in ms from the prompt (its
    /// reply's foot, "5s", as iter-864's); 0 when the transcript has no times.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub turn_ms: u64,
    /// For a `Role::Turn` message: the turn that just ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
    /// The model that wrote an assistant message ("claude-opus-4-7"); empty otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub model: String,
    /// The session that sent a user-role message (iter-864's peer prompt); empty for the user's.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub from: String,
}

impl Message {
    pub fn said(role: Role, text: impl Into<String>) -> Message {
        Message {
            role,
            text: text.into(),
            ..Message::default()
        }
    }
}

/// One tool call. It is `Running` until its result arrives (`Event::ToolDone`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Tool {
    /// Claude Code's tool-use id, which the result refers to.
    pub id: String,
    pub kind: ToolKind,
    /// The shell command an `Execute` call ran; empty otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    pub state: ToolState,
    /// The result's text, cut to its first `OUTPUT_LINES` lines.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output: String,
    /// The change an Edit, MultiEdit or Write call makes; `None` for other tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<Diff>,
    /// The subagent a Task or Agent call started; `None` for other tools.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subagent: Option<Subagent>,
    /// The plan a TodoWrite call sets, in order; empty for other tools.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub plan: Vec<PlanItem>,
    /// A shell run in the background (Bash `run_in_background`, or moved there at its timeout):
    /// its call stays `Running` from its start until Claude Code's task notification says it ended.
    #[serde(default, skip_serializing_if = "is_false")]
    pub background: bool,
    /// The file a background shell writes its output to on the agent's machine (as its result
    /// names it, `shell::output_file`), kept after it ends; empty for other calls.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub output_file: String,
}

/// One item of the agent's plan (its todo list).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct PlanItem {
    pub state: PlanState,
    pub text: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanState {
    #[default]
    Pending,
    Active,
    Done,
}

pub const OUTPUT_LINES: usize = 400;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolKind {
    Read,
    Edit,
    Search,
    Execute,
    Fetch,
    Think,
    #[default]
    Other,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ToolState {
    #[default]
    Running,
    Done,
    Failed,
    /// Stopped by an interrupt before it ended.
    Cancelled,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Role {
    #[default]
    User,
    Assistant,
    /// A tool call: `text` is its label and `tool` the call.
    Tool,
    /// A turn ended ("Worked for 3m 12s"): `turn` holds its facts, `text` is empty.
    Turn,
}

/// A finished turn, from the transcript's `turn_duration` line and its assistant messages.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Turn {
    /// From the user's prompt to the agent's last word, in ms.
    pub ms: u64,
    /// Output tokens the agent spent in it (thinking included).
    pub tokens: u64,
    /// When it ended, in ms since the Unix epoch (0: not known).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub end_ms: u64,
}

/// The turn in progress, for the "Working · 3m · 4.2k tok" line; sent while the agent is busy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Working {
    /// When the agent became busy, in ms since the Unix epoch (its session's `statusUpdatedAt`).
    pub since_ms: u64,
    /// Output tokens spent so far in this turn.
    pub tokens: u64,
}

/// An Edit, MultiEdit or Write call's change as unified-diff lines. `added` and `removed` count
/// the whole change; `lines` stops at `DIFF_LINES`, ending with a `Gap` when cut.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Diff {
    pub added: u32,
    pub removed: u32,
    pub lines: Vec<DiffLine>,
}

pub const DIFF_LINES: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct DiffLine {
    pub change: Change,
    /// The line without its newline; empty for a `Gap`.
    pub text: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Change {
    /// Context around a change.
    Same,
    Added,
    Removed,
    /// Lines left out: between two edits of a MultiEdit, or after the cut.
    Gap,
}

/// The subagent a Task/Agent call started. Its own messages and tool calls arrive as
/// `Event::Step`; its tool results as ordinary `Event::ToolDone` (tool ids are unique).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Subagent {
    /// Its type: "Explore", "general-purpose".
    pub kind: String,
    /// Still working. A background subagent keeps working after its call is `Done`.
    pub running: bool,
    /// What it did so far (its last `SUBAGENT_STEPS` messages), as a reset shows it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<Message>,
}

pub const SUBAGENT_STEPS: usize = 50;

/// A question the agent waits on (status `Waiting`): a permission prompt or a numbered menu,
/// read off its tmux pane. Answer with `POST /agents/{pid}/answer`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Ask {
    /// The prompt's heading ("Bash command", "Edit file"), or the question when there is none.
    pub title: String,
    /// The lines between the heading and the choices: what it wants to do, why, and the
    /// question ("Do you want to proceed?").
    pub detail: Vec<String>,
    /// The shell command a Bash permission asks about; empty otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub command: String,
    pub choices: Vec<Choice>,
    /// Index into `choices` of the highlighted one (Enter would pick it).
    pub selected: usize,
    /// When it began asking, in ms since the Unix epoch: the transcript's time of the call it
    /// waits on (the card's age, "1 min"); 0 when unknown.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub since_ms: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Choice {
    /// What answering types: the choice's number ("1"), or `SUBMIT` for a question taking several.
    pub key: String,
    /// "Yes, and don't ask again for cargo commands in this project".
    pub label: String,
    /// In a question taking several: whether its box is ticked; `None` for any other choice.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub checked: Option<bool>,
    /// The free-text choice ("Type something"): answered with the user's own words.
    #[serde(default, skip_serializing_if = "is_false")]
    pub typed: bool,
}

/// The key of a question taking several's Submit row: goes on with the boxes ticked.
pub const SUBMIT: &str = "submit";

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}
