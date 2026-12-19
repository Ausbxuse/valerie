//! The bodies of the requests sent to an agent (send, edit, revert, answer, pane): what the
//! desktop posts and the server reads.

use serde::{Deserialize, Serialize};

use crate::agents::Diff;

/// The body of `POST /agents/{pid}/send`: a message typed into the agent's prompt.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Send {
    pub text: String,
}

/// The body of `POST /agents/{pid}/rename`: the agent's tmux window's new name.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Rename {
    pub name: String,
}

/// The body of `POST /agents/{pid}/move`: the agent's tmux window goes just before (or `after`)
/// the window of agent `to`, in the same tmux session.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Move {
    pub to: u32,
    pub after: bool,
}

/// The body of `POST /agents/{pid}/edit`: Claude Code's rewind to just before the earlier
/// prompt `was` (`nth` later prompts say the same words; 0: the last such), then `text` sent in
/// its place. The turns after it are abandoned; the files they changed stay.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Edit {
    pub was: String,
    pub nth: usize,
    pub text: String,
}

/// The body of `POST /agents/{pid}/revert` and `/agents/{pid}/line`: one hunk of an edit the
/// agent made to the file at `path` (absolute, on the agent's machine).
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Hunk {
    pub path: String,
    pub diff: Diff,
}

/// The body of `POST /agents/{pid}/answer`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Answer {
    /// One of the asked `Choice`s' `key`.
    pub key: String,
    /// The user's own words for a `typed` choice; empty otherwise.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
}

/// Where an agent's own terminal is (`GET /agents/{pid}/pane`): its tmux pane on `host`.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct PaneAt {
    /// The machine to reach it on (`ssh host`).
    pub host: String,
    /// The tmux server's socket on that machine.
    pub socket: String,
    pub session: String,
    /// The pane's window (`@3`) and the pane (`%5`).
    pub window: String,
    pub pane: String,
    /// The window's size before anyone attached, to put back after.
    pub cols: u16,
    pub rows: u16,
}
