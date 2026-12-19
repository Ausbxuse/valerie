//! The hosts picker's rows (Alt-Shift-Enter, iter-864 `host_items`): this machine, then the server's hosts and its agents' machines, each once by its ssh alias; Enter opens a window whose shells run there.

use valerie_proto::{Agent, Host};

use super::item::{Go, Item, Kind};
use crate::term::remote::alias;

/// The rows: `here` first ("this machine"), then each other host with whether it is up.
pub fn items(here: &str, hosts: &[Host], agents: &[Agent]) -> Vec<Item> {
    let mut rows: Vec<(String, &str)> = vec![(here.to_string(), "this machine")];
    let listed = hosts.iter().map(|h| (h.name.as_str(), h.up));
    let running = agents.iter().map(|a| (a.host.as_str(), true));
    for (name, up) in listed.chain(running) {
        let name = alias(name);
        if !name.is_empty() && !rows.iter().any(|(n, _)| n == name) {
            rows.push((name.to_string(), if up { "online" } else { "offline" }));
        }
    }
    let row = |(name, note): (String, &str)| {
        Item::new(Kind::Host, name.clone(), note.into(), Go::Host(name))
    };
    rows.into_iter().map(row).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn here_first_then_each_host_once_by_its_alias() {
        let hosts = [
            Host {
                name: "hub1.tail".into(),
                up: true,
            },
            Host {
                name: "gpu-001".into(),
                up: false,
            },
        ];
        let agent = |host: &str| Agent {
            host: host.into(),
            pid: 1,
            name: String::new(),
            cwd: String::new(),
            status: valerie_proto::Status::Idle,
            last: Vec::new(),
        };
        let rows = items("desk", &hosts, &[agent("hub1"), agent("desk"), agent("")]);
        let got: Vec<(&str, &str)> = rows
            .iter()
            .map(|i| (i.label.as_str(), i.detail.as_str()))
            .collect();
        assert_eq!(
            got,
            [
                ("desk", "this machine"),
                ("hub1", "online"),
                ("gpu-001", "offline")
            ]
        );
        assert_eq!(rows[1].go, Go::Host("hub1".into()));
    }
}
