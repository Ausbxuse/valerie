//! Which hook events an agent list's change fires, as iter-864's agent_event: an agent turning
//! to asking (`agent.needs_input`), or from busy to idle (`agent.done`); and the variables a
//! hook gets for it. Pure: no I/O.

use std::collections::HashMap;

use valerie_proto::{Agent, AgentId, Status};

pub const NEEDS_INPUT: &str = "agent.needs_input";
pub const DONE: &str = "agent.done";

/// The event a state change fires (None: nothing to tell); a new agent that already asks is news.
pub fn event(before: Option<Status>, now: Status) -> Option<&'static str> {
    match (before, now) {
        (Some(Status::Waiting), Status::Waiting) => None,
        (_, Status::Waiting) => Some(NEEDS_INPUT),
        (Some(Status::Busy), Status::Idle) => Some(DONE),
        _ => None,
    }
}

/// The agents' last states, so each change fires once.
#[derive(Default)]
pub struct Seen {
    last: Option<HashMap<AgentId, Status>>,
}

impl Seen {
    /// The events `list` fires against the last list (none until the first agents arrive: the
    /// app's start is no news), each with its agent.
    pub fn diff<'a>(&mut self, list: &'a [Agent]) -> Vec<(&'static str, &'a Agent)> {
        let now: HashMap<AgentId, Status> = list.iter().map(|a| (a.id(), a.status)).collect();
        let last = self.last.replace(now).filter(|l| !l.is_empty());
        let Some(last) = last else {
            return Vec::new();
        };
        let fired = list.iter().filter_map(|a| {
            let ev = event(last.get(&a.id()).copied(), a.status)?;
            Some((ev, a))
        });
        fired.collect()
    }
}

/// A hook's variables for agent `a`: its name, id, folder, the folder's last part, its host.
pub fn vars(a: &Agent) -> Vec<(&'static str, String)> {
    let project = a.cwd.rsplit('/').find(|p| !p.is_empty()).unwrap_or("");
    vec![
        ("agent", a.name.clone()),
        ("agent_id", a.id().to_string()),
        ("project", project.to_string()),
        ("cwd", a.cwd.clone()),
        ("host", a.host.clone()),
    ]
}
