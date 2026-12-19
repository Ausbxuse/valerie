//! Machines' agent lists as one (`GET /agents`): the hub's `Hosts` and `Agents` events, made
//! by the server's hub from its workers and by the desktop from the configured hub and local worker.

use crate::{Agent, Event, Host};

/// One machine as last seen: down while its server doesn't answer, and then without agents.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub name: String,
    pub up: bool,
    pub agents: Vec<Agent>,
}

/// One update, the asked machine first; a machine alone sends only its list, as before hosts
/// existed.
pub fn frame(mut machines: Vec<Machine>) -> Vec<Event> {
    if machines.len() == 1 {
        return vec![Event::Agents(machines.remove(0).agents)];
    }
    let hosts = machines.iter().map(|m| Host {
        name: m.name.clone(),
        up: m.up,
    });
    let hosts = hosts.collect();
    let agents = machines.into_iter().flat_map(|m| m.agents).collect();
    vec![Event::Hosts(hosts), Event::Agents(agents)]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn machine(name: &str, up: bool, pids: &[u32]) -> Machine {
        let agent = |pid: u32| {
            let json =
                format!(r#"{{"host":"{name}","pid":{pid},"name":"a","cwd":"/","status":"idle"}}"#);
            serde_json::from_str::<Agent>(&json).expect("an agent")
        };
        Machine {
            name: name.into(),
            up,
            agents: pids.iter().copied().map(agent).collect(),
        }
    }

    #[test]
    fn machines_list_as_one() {
        let alone = frame(vec![machine("hub1", true, &[1])]);
        assert!(matches!(&alone[..], [Event::Agents(a)] if a.len() == 1));
        let all = frame(vec![
            machine("hub1", true, &[1, 2]),
            machine("desk", false, &[]),
            machine("gpu-001", true, &[3]),
        ]);
        let [Event::Hosts(hosts), Event::Agents(agents)] = &all[..] else {
            panic!("hosts then agents: {all:?}");
        };
        let names: Vec<_> = hosts.iter().map(|h| (h.name.as_str(), h.up)).collect();
        assert_eq!(names, [("hub1", true), ("desk", false), ("gpu-001", true)]);
        let pids: Vec<_> = agents.iter().map(|a| a.pid).collect();
        assert_eq!(pids, [1, 2, 3]);
    }
}
