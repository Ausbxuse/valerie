//! The launch feature's wire types: the projects a new agent can start in, the task that starts
//! it (project, claude or codex, first prompt) and where it started.

use serde::{Deserialize, Serialize};

/// The agent program a task runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Runtime {
    #[default]
    Claude,
    Codex,
}

impl Runtime {
    pub const ALL: [Runtime; 2] = [Runtime::Claude, Runtime::Codex];

    /// Its command, as typed in a shell.
    pub fn command(self) -> &'static str {
        match self {
            Runtime::Claude => "claude",
            Runtime::Codex => "codex",
        }
    }
}

/// `GET /projects`: the folders a task can start in, on the server's host.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Projects {
    /// The server's host name ("hub1").
    pub host: String,
    /// Absolute paths, root by root, sorted within each.
    pub dirs: Vec<String>,
}

/// `POST /launch`: a new agent in `cwd` running `runtime` with `prompt` as its first message.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Launch {
    pub cwd: String,
    pub runtime: Runtime,
    pub prompt: String,
    /// A past session to continue (`claude --resume <id>`) in place of a first prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resume: Option<String>,
}

/// Where a launched agent runs.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Launched {
    /// Its tmux pane ("%12") and window name.
    pub pane: String,
    pub window: String,
    /// The agent's pid once the server lists it (a Claude agent within a few seconds); `None`
    /// for codex, or a Claude Code that hasn't started its session yet.
    pub pid: Option<u32>,
}
