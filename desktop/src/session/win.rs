//! One saved window: its columns in order (kind, width, focus), its agent, host, name and
//! folders; to and from JSON (no gpui, no I/O).

use serde_json::{Value, json};
use valerie_proto::AgentId;

#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Agent,
    /// A terminal and its tmux session's name (`term-N`).
    Term(String),
    Todo,
    /// The editor and the files open in it.
    Editor(Vec<String>),
    Viewer(String),
    /// A browser column and its page's address.
    Browser(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Col {
    pub kind: Kind,
    /// A share of the window.
    pub share: f32,
    pub max: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Win {
    pub cols: Vec<Col>,
    /// The focused column's place in `cols`.
    pub focus: usize,
    pub agent: Option<AgentId>,
    /// The agent's name and folder when last seen: an agent gone since shows as ended, resumable.
    pub agent_name: Option<String>,
    pub agent_cwd: Option<String>,
    /// The machine the window's columns run on: picked (`Alt-Shift-Enter`), else its agent's.
    pub host: Option<String>,
    /// The window's own name and folder (rename, change directory), when given.
    pub name: Option<String>,
    pub root: Option<String>,
    /// The folder a window without an agent was made in (`Alt-Enter`, `Alt-Shift-n`).
    pub dir: Option<String>,
    /// Its views: how many columns show at once (none: the free strip), the arrangement per count.
    pub views: Option<u8>,
    pub arrangement: [u8; 4],
    /// Made and not yet given its shell; a window saved without it (an older file, an imported
    /// one) was made before and never gets one.
    pub shell_due: bool,
}

impl Win {
    /// Whether the window has the agent's column (a window made without an agent has none).
    pub fn has_agent_col(&self) -> bool {
        self.cols.iter().any(|c| c.kind == Kind::Agent)
    }

    pub fn json(&self) -> Value {
        let cols: Vec<Value> = self.cols.iter().map(col_json).collect();
        let agent = (self.agent.as_ref()).map(|a| json!({ "host": a.host, "pid": a.pid }));
        json!({ "cols": cols, "focus": self.focus, "agent": agent, "host": self.host,
            "agent_name": self.agent_name, "agent_cwd": self.agent_cwd,
            "name": self.name, "root": self.root, "dir": self.dir,
            "views": self.views, "arrangement": self.arrangement, "shell_due": self.shell_due })
    }

    /// The window in `v`; None when a column is broken.
    pub fn of(v: &Value) -> Option<Win> {
        let cols = v["cols"]
            .as_array()?
            .iter()
            .map(col_of)
            .collect::<Option<Vec<_>>>()?;
        let text = |k: &str| v[k].as_str().map(str::to_string);
        let focus = v["focus"].as_u64().unwrap_or(0) as usize;
        Some(Win {
            focus: focus.min(cols.len().saturating_sub(1)),
            cols,
            agent: agent_of(&v["agent"]),
            host: text("host"),
            agent_name: text("agent_name"),
            agent_cwd: text("agent_cwd"),
            name: text("name"),
            root: text("root"),
            dir: text("dir"),
            views: v["views"].as_u64().map(|n| n.clamp(1, 4) as u8),
            arrangement: serde_json::from_value(v["arrangement"].clone()).unwrap_or_default(),
            shell_due: v["shell_due"].as_bool().unwrap_or(false),
        })
    }
}

/// The machine a window's columns reopen on, as saved: the picked host, else its agent's (the
/// agents list isn't there yet at start, so it is saved, not looked up); none for this machine.
pub fn window_host(picked: Option<&str>, agent: Option<&AgentId>) -> Option<String> {
    let host = picked.or(agent.map(|a| a.host.as_str()))?;
    (!host.is_empty()).then(|| host.to_string())
}

fn col_json(c: &Col) -> Value {
    let (kind, arg) = match &c.kind {
        Kind::Agent => ("agent", Value::Null),
        Kind::Term(name) => ("term", json!(name)),
        Kind::Todo => ("todo", Value::Null),
        Kind::Editor(files) => ("editor", json!(files)),
        Kind::Viewer(path) => ("viewer", json!(path)),
        Kind::Browser(url) => ("browser", json!(url)),
    };
    json!({ "kind": kind, "arg": arg, "share": c.share, "max": c.max })
}

fn col_of(v: &Value) -> Option<Col> {
    let arg = &v["arg"];
    let text = || arg.as_str().map(str::to_string);
    let kind = match v["kind"].as_str()? {
        "agent" => Kind::Agent,
        "term" => Kind::Term(text()?),
        "todo" => Kind::Todo,
        "editor" => Kind::Editor(serde_json::from_value(arg.clone()).ok()?),
        "viewer" => Kind::Viewer(text()?),
        "browser" => Kind::Browser(text()?),
        _ => return None,
    };
    Some(Col {
        kind,
        share: v["share"].as_f64()? as f32,
        max: v["max"].as_bool().unwrap_or(false),
    })
}

pub(super) fn agent_of(v: &Value) -> Option<AgentId> {
    Some(AgentId {
        host: v["host"].as_str()?.to_string(),
        pid: u32::try_from(v["pid"].as_u64()?).ok()?,
    })
}
