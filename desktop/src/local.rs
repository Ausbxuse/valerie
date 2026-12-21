//! This machine as a host: its own valerie-server on the loopback (scripts/run's user service),
//! followed beside the configured hub and merged into one agent list as a hub merges its workers;
//! requests for this machine's agents and its past sessions go to it, not through the hub.

use std::sync::mpsc;

use futures::channel::mpsc::UnboundedSender;
use valerie_proto::hosts::{Machine, frame};
use valerie_proto::past::{Pasts, merge};
use valerie_proto::{Agent, Event, Host, routes};

use crate::client::{self, Line};
use crate::term::link::this_machine;

/// Optional second stream for a desktop that is also a worker.
pub fn base() -> Option<String> {
    crate::connections::settings().local.clone()
}

/// `/hosts/{this machine}/rest` as this machine's server and `/rest`.
pub fn route(path: &str) -> Option<(String, String)> {
    let base = base()?;
    let rest = path
        .strip_prefix("/hosts/")?
        .strip_prefix(&this_machine())?;
    rest.starts_with('/').then(|| (base, rest.to_owned()))
}

/// `GET /past` here and on the hub as one list; `None` for any other path.
pub fn past(path: &str) -> Option<Result<String, String>> {
    let here = base()?;
    if path.split('?').next() != Some(routes::PAST) {
        return None;
    }
    let read = |base: &str| -> Result<Pasts, String> {
        let body = client::get_at(base, path)?;
        serde_json::from_str(&body).map_err(|e| e.to_string())
    };
    let hub = read(&client::base());
    let mut mine = read(&here).unwrap_or_default().items;
    for p in &mut mine {
        p.host = this_machine();
    }
    let lists = match hub {
        Ok(hub) => vec![hub.items, mine],
        Err(why) if mine.is_empty() => return Some(Err(why)),
        Err(_) => vec![mine],
    };
    Some(serde_json::to_string(&merge(lists)).map_err(|e| e.to_string()))
}

/// Which stream a line came from.
enum From {
    Hub(Line),
    Here(Line),
}

/// Follows the hub's `GET /agents` and this machine's (`here`) on their own threads, handing
/// `tx` the merged list after every change until `tx` closes.
pub fn agents(here: String, tx: UnboundedSender<Event>) {
    let (seen, lines) = mpsc::channel();
    let hub = seen.clone();
    std::thread::spawn(move || {
        client::follow(&client::base(), routes::AGENTS, &mut |line| {
            if let Line::Up(up) = line {
                client::link(up);
            }
            hub.send(From::Hub(line)).is_ok()
        })
    });
    std::thread::spawn(move || {
        client::follow(&here, routes::AGENTS, &mut |line| {
            seen.send(From::Here(line)).is_ok()
        })
    });
    std::thread::spawn(move || {
        let mut both = Both::new(this_machine());
        for line in lines {
            let events = both.take(line);
            if events.into_iter().any(|e| tx.unbounded_send(e).is_err()) {
                return;
            }
        }
    });
}

/// The hub's last list and this machine's (pure: lines in, events to show out).
struct Both {
    hosts: Vec<Host>,
    hub: Vec<Agent>,
    here: Machine,
}

impl Both {
    fn new(name: String) -> Both {
        let here = Machine {
            name,
            up: false,
            agents: Vec::new(),
        };
        Both {
            hosts: Vec::new(),
            hub: Vec::new(),
            here,
        }
    }

    /// One line in; the events that change what the view shows.
    fn take(&mut self, line: From) -> Vec<Event> {
        match line {
            From::Hub(Line::Event(event)) => self.hub_event(*event),
            From::Here(Line::Event(event)) => self.here_event(*event),
            // A connected socket doesn't tell us which agents survived a restart.
            // Only here_event can publish the first list (including an empty one).
            From::Here(Line::Up(false)) if self.here.up => {
                self.here.up = false;
                self.here.agents.clear();
                self.frame()
            }
            From::Hub(Line::Up(_)) | From::Here(Line::Up(_)) => Vec::new(),
        }
    }

    fn hub_event(&mut self, event: Event) -> Vec<Event> {
        match event {
            Event::Hosts(hosts) => {
                self.hosts = hosts;
                Vec::new()
            }
            Event::Agents(agents) => {
                self.hub = agents;
                self.frame()
            }
            other => vec![other],
        }
    }

    fn here_event(&mut self, event: Event) -> Vec<Event> {
        let Event::Agents(mut agents) = event else {
            return Vec::new();
        };
        for a in &mut agents {
            a.host = self.here.name.clone();
        }
        self.here.up = true;
        self.here.agents = agents;
        self.frame()
    }

    /// The hub's machines (the hub first, holding the list it sent), then this one: what the hub
    /// relays of this machine (the hub may follow its reverse tunnel) is left out, this
    /// machine's own server says it first-hand.
    fn frame(&self) -> Vec<Event> {
        let me = &self.here.name;
        let hub = |name: String, up| Machine {
            name,
            up,
            agents: Vec::new(),
        };
        let mut machines: Vec<Machine> = match self.hosts.is_empty() {
            false => self
                .hosts
                .iter()
                .filter(|h| &h.name != me)
                .map(|h| hub(h.name.clone(), h.up))
                .collect(),
            true => match self.hub.first() {
                Some(a) => vec![hub(a.host.clone(), true)],
                None => vec![],
            },
        };
        if let Some(first) = machines.first_mut() {
            let relayed = |a: &&Agent| &a.host != me;
            first.agents = self.hub.iter().filter(relayed).cloned().collect();
        }
        machines.push(self.here.clone());
        frame(machines)
    }
}

#[cfg(test)]
#[path = "local_tests.rs"]
mod tests;
