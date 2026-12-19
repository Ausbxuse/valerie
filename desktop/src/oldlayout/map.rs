//! The old app's windows (iter-864's `layout.json` and `nvim-buffers.json`) as this app's saved
//! windows: name, folder, host and columns; an agent's column only for a listed agent no window
//! has yet (no gpui, no I/O).

use serde_json::Value;
use valerie_proto::{Agent, AgentId};

use crate::session::model::{Col, Kind, Win};

/// What the mapping needs to know of this run.
pub struct Here<'a> {
    /// This machine's short name: a window with neither shell host nor agent is here.
    pub machine: &'a str,
    /// The agents listed now.
    pub live: &'a [Agent],
    /// The windows there already (their agents are taken; one of the same name, folder and
    /// host is not imported again).
    pub windows: &'a [Win],
    /// A host as the old app saved it (a tailnet address) to its short name.
    pub name_of: &'a dyn Fn(&str) -> String,
}

/// Every old window not here yet, in the old order.
pub fn windows(layout: &Value, buffers: &Value, here: &Here) -> Vec<Win> {
    let mut taken: Vec<AgentId> = here
        .windows
        .iter()
        .filter_map(|w| w.agent.clone())
        .collect();
    let mut out: Vec<Win> = Vec::new();
    for old in layout["windows"].as_array().into_iter().flatten() {
        let win = window(old, buffers, here, &mut taken);
        let same = |w: &Win| (&w.name, &w.root, &w.host) == (&win.name, &win.root, &win.host);
        if !here.windows.iter().chain(&out).any(same) {
            out.push(win);
        }
    }
    out
}

fn window(old: &Value, buffers: &Value, here: &Here, taken: &mut Vec<AgentId>) -> Win {
    let text = |k: &str| old[k].as_str().map(str::to_string);
    let agent_key = text("agent");
    let agent = agent_key
        .as_deref()
        .and_then(|k| live_agent(k, &text("name"), here.live, taken));
    if let Some(a) = &agent {
        taken.push(a.id());
    }
    let host = text("shell_host").map(|h| (here.name_of)(&h)).or_else(|| {
        let key = agent_key.as_deref()?;
        Some(key.split(':').next()?.to_string())
    });
    let n = old["n"].as_u64().map(|n| n.to_string()).unwrap_or_default();
    let files = editor_files(&buffers["windows"][n.as_str()]);
    let strip = &old["strip"];
    let focus = strip["focus"].as_u64().unwrap_or(0) as usize;
    let mut win = Win {
        agent_name: agent.as_ref().map(|a| a.name.clone()),
        agent_cwd: agent.as_ref().map(|a| a.cwd.clone()),
        agent: agent.as_ref().map(Agent::id),
        host: Some(
            host.filter(|h| !h.is_empty())
                .unwrap_or_else(|| here.machine.into()),
        ),
        name: text("name"),
        root: text("root"),
        dir: text("root"),
        ..Win::default()
    };
    for (at, c) in strip["columns"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
    {
        let Some(kind) = kind(&c["pane"], &files) else {
            continue;
        };
        if kind == Kind::Agent && win.agent.is_none() {
            continue;
        }
        if at <= focus {
            win.focus = win.cols.len();
        }
        let share = c["width"]["proportion"].as_f64().unwrap_or(0.5) as f32;
        let max = c["full"].as_bool().unwrap_or(false);
        win.cols.push(Col { kind, share, max });
    }
    win
}

/// A column's kind; None for one this app has no column for (files, review, the empty column).
/// A terminal is a new shell: the old one lives in the old app's own tmux server.
fn kind(pane: &Value, files: &[String]) -> Option<Kind> {
    let text = |k: &str| pane[k].as_str().map(str::to_string);
    Some(match pane["kind"].as_str()? {
        "agent" => Kind::Agent,
        "terminal" => Kind::Term(String::new()),
        "todo" => Kind::Todo,
        "browser" => Kind::Browser(text("url")?),
        "viewer" | "preview" => Kind::Viewer(text("path")?),
        "editor" if !files.is_empty() => Kind::Editor(files.to_vec()),
        "editor" => Kind::Editor(text("path").into_iter().collect()),
        _ => return None,
    })
}

/// The files open in a window's nvim, current one last (it shows).
fn editor_files(saved: &Value) -> Vec<String> {
    let current = saved["current"].as_str();
    let bufs = saved["bufs"].as_array().into_iter().flatten();
    let mut files: Vec<String> = bufs
        .filter_map(|b| b["path"].as_str())
        .filter(|p| Some(*p) != current)
        .map(str::to_string)
        .collect();
    files.extend(current.map(str::to_string));
    files
}

/// The listed agent an old window's agent is (`host:%pane:pid:@window:pid`): the same
/// machine and process, else the only one named as the window; none when a window has it.
fn live_agent(
    key: &str,
    name: &Option<String>,
    live: &[Agent],
    taken: &[AgentId],
) -> Option<Agent> {
    let mut parts = key.split(':');
    let host = parts.next()?;
    let pids: Vec<u32> = parts.filter_map(|p| p.parse().ok()).collect();
    let free = |a: &&Agent| !taken.contains(&a.id());
    let same = live
        .iter()
        .filter(free)
        .find(|a| a.host == host && pids.contains(&a.pid));
    let named = || {
        let mut by_name = live
            .iter()
            .filter(free)
            .filter(|a| Some(&a.name) == name.as_ref());
        let one = by_name.next()?;
        by_name.next().is_none().then_some(one)
    };
    same.or_else(named).cloned()
}

/// Gives each new terminal of `win` a number no session on its host has (`taken`, which takes
/// it): the windows are made at once, before any of their sessions exists to be seen as taken.
pub fn number_terms(win: &mut Win, taken: &mut Vec<usize>) {
    for col in &mut win.cols {
        if col.kind == Kind::Term(String::new()) {
            let n = crate::shell::features::free_number(taken);
            taken.push(n);
            col.kind = Kind::Term(format!("term-{n}"));
        }
    }
}

#[cfg(test)]
#[path = "map_tests.rs"]
mod tests;
