//! The agent conversation as the strip's first column: its header says NORM (INSR while the
//! composer has the keys), where the agent works, and its state as the phone words it (working:
//! for how long); the shell adds its running subagents' meter.

use gpui::App;
use valerie_proto::{Agent, Status};

use super::column::{Column, Header, State, Tint};
use crate::agents::live;
use crate::agents::view::AgentsView;

impl Column for AgentsView {
    fn header(&self, _: &App) -> Header {
        let Some(agent) = self.state().agent() else {
            if let Some(saved) = self.state().preview_agent() {
                return Header {
                    mode: self.mode(),
                    place: place(saved),
                    ..Header::default()
                };
            }
            return self
                .state()
                .ended
                .as_ref()
                .map_or_else(Header::default, ended);
        };
        // iter-864's agent_caps: working says for how long ("<1m" until the turn's start is known)
        let (text, tint) = match agent.status {
            Status::Busy => (self.worked(), Tint::Work),
            Status::Waiting => ("Asks".into(), Tint::Asks),
            Status::Idle => ("Idle".into(), Tint::Plain),
        };
        Header {
            caps: Vec::new(),
            mode: self.mode(),
            place: place(agent),
            state: Some(State { text, tint }),
            agent: Some(agent.id()),
            ..Header::default()
        }
    }

    fn icon(&self, _: &App) -> &'static str {
        "rail-chat"
    }

    fn follows(&self, _: &App) -> Option<u64> {
        Some(follows(self.state()))
    }
}

/// What the shell draws of the agents: each one's name, folder, machine and state (the rail, the
/// bar's counts, the desks), the open and the ended one, the machines; not their conversations.
fn follows(s: &crate::agents::state::Agents) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let agent = |a: &Agent, h: &mut std::collections::hash_map::DefaultHasher| {
        (&a.host, a.pid, &a.name, &a.cwd, a.status as u8).hash(h);
    };
    s.list.iter().for_each(|a| agent(a, &mut h));
    s.ended.iter().for_each(|a| agent(a, &mut h));
    s.open.as_ref().map(|o| (&o.host, o.pid)).hash(&mut h);
    s.hosts.iter().for_each(|m| (&m.name, m.up).hash(&mut h));
    h.finish()
}

impl AgentsView {
    /// How long its turn has run, in whole minutes ("<1m", "3m").
    fn worked(&self) -> String {
        let secs = (self.state().working.as_ref())
            .map_or(0, |w| live::elapsed(w, std::time::SystemTime::now()));
        live::worked_for(secs)
    }
}

/// An agent gone from the list: where it worked, and that it ended.
fn ended(agent: &Agent) -> Header {
    Header {
        caps: Vec::new(),
        mode: "NORM",
        place: place(agent),
        state: Some(State {
            text: "Ended".into(),
            tint: Tint::Plain,
        }),
        ..Header::default()
    }
}

/// Where the agent works: its folder, and the machine when it says so ("~/x · gpu-001").
fn place(agent: &Agent) -> String {
    match agent.host.as_str() {
        "" => agent.cwd.clone(),
        host => format!("{} · {host}", agent.cwd),
    }
}

#[cfg(test)]
mod tests {
    use super::follows;
    use crate::agents::state::Agents;
    use valerie_proto::{Agent, Message, Role, Status};

    /// 2 s of a thread growing a line every 300 ms, as a Claude Code session streams (its list
    /// entry's last messages with it): none of them is the shell's, so none redraws the window
    /// (each one did, twice: ~280 frames over 2 s on desk); the agent going idle is.
    #[test]
    fn a_growing_thread_is_none_of_the_shells() {
        let busy = Agent {
            host: "hub1".into(),
            pid: 7,
            name: "busy".into(),
            cwd: "~/src/x".into(),
            status: Status::Busy,
            last: Vec::new(),
        };
        let mut s = Agents::default();
        s.open = Some(busy.id());
        s.list.push(busy);
        let mut was = follows(&s);
        let mut redraws = 0;
        for i in 0..7 {
            let line = Message {
                role: Role::Assistant,
                text: format!("line {i}"),
                ..Message::default()
            };
            s.messages.push(line.clone());
            s.list[0].last.push(line);
            redraws += u32::from(std::mem::replace(&mut was, follows(&s)) != was);
        }
        assert_eq!(redraws, 0);
        s.list[0].status = Status::Idle;
        assert_ne!(follows(&s), was, "its state is the rail's and the bar's");
    }
}
