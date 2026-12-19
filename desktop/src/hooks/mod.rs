//! Event hooks (`[[on]]` in config.toml, iter-864's row 43): a command run when an agent starts
//! asking (`agent.needs_input`) or finishes a turn (`agent.done`). `run` is a list (a `{name}` in
//! an argument is that variable) or a string for `sh -c`; every hook also gets `VALERIE_EVENT`
//! and `VALERIE_<NAME>` for each variable; it runs detached, killed after `timeout` seconds
//! (10 by default); a failure goes to stderr.

mod events;

use std::process::{Command, Stdio};

use gpui::{App, Entity};

use crate::agents::view::AgentsView;
use events::Seen;

/// One `[[on]]` table.
#[derive(Clone, Debug, PartialEq)]
pub struct Hook {
    pub event: String,
    /// The program and its arguments, `{name}`s not yet filled.
    pub run: Vec<String>,
    pub timeout: u32,
}

/// The `[[on]]` tables of `text` (a config.toml), in file order; a malformed one is skipped.
pub fn parse(text: &str) -> Vec<Hook> {
    let Ok(doc) = text.parse::<toml_edit::DocumentMut>() else {
        return Vec::new();
    };
    let Some(tables) = doc.get("on").and_then(|i| i.as_array_of_tables()) else {
        return Vec::new();
    };
    tables.iter().filter_map(hook).collect()
}

fn hook(t: &toml_edit::Table) -> Option<Hook> {
    let event = t.get("event")?.as_str()?.to_string();
    let run = t.get("run")?.as_value()?;
    let run = match (run.as_str(), run.as_array()) {
        (Some(line), _) => ["sh", "-c", line].map(String::from).to_vec(),
        (_, Some(list)) => list
            .iter()
            .map(|v| v.as_str().map(String::from))
            .collect::<Option<_>>()?,
        _ => return None,
    };
    let timeout = t.get("timeout").and_then(|v| v.as_integer()).unwrap_or(10);
    let timeout = u32::try_from(timeout.clamp(1, 3600)).unwrap_or(10);
    (!run.is_empty()).then_some(Hook {
        event,
        run,
        timeout,
    })
}

/// `arg` with each `{name}` replaced by its variable's value.
pub fn fill(arg: &str, vars: &[(&str, String)]) -> String {
    let mut out = arg.to_string();
    for (k, v) in vars {
        out = out.replace(&format!("{{{k}}}"), v);
    }
    out
}

/// Runs the agents' hooks for the app's life: each change of the agents list fires its events'
/// `[[on]]` commands, as the config reads now.
pub fn follow(agents: &Entity<AgentsView>, cx: &mut App) {
    let mut seen = Seen::default();
    cx.observe(agents, move |agents, cx| {
        let list = &agents.read(cx).state().list;
        let fired = seen.diff(list);
        if fired.is_empty() {
            return;
        }
        let hooks = parse(&crate::config::text().1);
        for (ev, agent) in fired {
            let vars = events::vars(agent);
            for h in hooks.iter().filter(|h| h.event == ev) {
                run(h, ev, &vars);
            }
        }
    })
    .detach();
}

/// Starts `h` under `timeout`, its output discarded; nothing waits on it.
fn run(h: &Hook, event: &str, vars: &[(&str, String)]) {
    let mut cmd = Command::new("timeout");
    cmd.arg(h.timeout.to_string());
    cmd.args(h.run.iter().map(|a| fill(a, vars)));
    cmd.env("VALERIE_EVENT", event);
    for (k, v) in vars {
        cmd.env(format!("VALERIE_{}", k.to_ascii_uppercase()), v);
    }
    let started = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    match started {
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(e) => eprintln!("valerie: hook {event} {:?}: {e}", h.run),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
