//! Agents of every machine: a hub follows each worker's valerie-server, lists their agents with
//! its own and passes requests for a worker's agent to that worker.

pub mod client;
pub mod follow;
pub mod forward;
pub mod merge;
pub mod past;

use std::sync::Arc;

use tokio::sync::watch;

/// This machine's name and the workers it serves agents of (none on a worker).
pub struct Hosts {
    pub name: String,
    /// (name, base URL such as "http://192.0.2.8:7900")
    pub workers: Vec<(String, String)>,
}

impl Default for Hosts {
    fn default() -> Hosts {
        Hosts {
            name: hostname(),
            workers: Vec::new(),
        }
    }
}

/// The kernel's host name ("hub1").
pub fn hostname() -> String {
    let name = std::fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default();
    short(&name)
}

/// The machine's short name ("gpu-001.example.org" → "gpu-001"), as hubs call it.
fn short(name: &str) -> String {
    name.trim().split('.').next().unwrap_or_default().to_owned()
}

/// One worker as last seen: down while its server doesn't answer, and then without agents.
pub type Worker = valerie_proto::hosts::Machine;

/// The hub's view of its workers, always current.
pub struct Remote {
    pub name: String,
    pub urls: Vec<(String, String)>,
    pub workers: watch::Receiver<Vec<Worker>>,
    /// Kept so the list stays open on a machine without workers.
    _workers: Arc<watch::Sender<Vec<Worker>>>,
}

impl Remote {
    pub fn url(&self, host: &str) -> Option<&str> {
        let found = self.urls.iter().find(|(name, _)| name == host);
        found.map(|(_, url)| url.as_str())
    }
}

/// Starts following every worker. Must run inside the tokio runtime.
pub fn start(hosts: Hosts) -> Remote {
    let down = |name: &String| Worker {
        name: name.clone(),
        up: false,
        agents: Vec::new(),
    };
    let (tx, workers) = watch::channel(hosts.workers.iter().map(|(n, _)| down(n)).collect());
    let tx = Arc::new(tx);
    for (at, (_, url)) in hosts.workers.iter().enumerate() {
        tokio::spawn(follow::follow(tx.clone(), at, url.clone()));
    }
    Remote {
        name: hosts.name,
        urls: hosts.workers,
        workers,
        _workers: tx,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn hosts_go_by_their_short_name() {
        for (name, want) in [("gpu-001.example.org\n", "gpu-001"), ("hub1\n", "hub1")] {
            assert_eq!(super::short(name), want);
        }
    }
}
