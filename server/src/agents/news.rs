//! What the phone's notifications are told of the agents: each one waiting on a question
//! (`ask:host:pid`, on any machine) and each finish here not opened since (`done:host:pid:at`,
//! only this machine keeps seen marks), named as the app's handoffs are (valkrie's
//! data/Valerie.kt). LESLEY's own window is left out, as valkrie-sync left it: her replies are
//! told as hers.

use tokio::sync::watch;
use valerie_proto::Status;

use crate::agents::list::{Session, Sessions};
use crate::hosts::Worker;
use crate::usage::marks::Marks;
use crate::AppState;

/// A finish time the app takes for one: ms since the epoch (a Codex agent's may be anything).
const SANE_MS: u64 = 1_000_000_000_000;

/// The agents' sources, followed for one wait.
pub struct News {
    name: String,
    sessions: Sessions,
    workers: watch::Receiver<Vec<Worker>>,
    seen: watch::Receiver<Marks>,
}

impl News {
    pub fn follow(state: &AppState) -> News {
        News {
            name: state.hosts.name.clone(),
            sessions: state.sessions.clone(),
            workers: state.hosts.workers.clone(),
            seen: state.seen.clone(),
        }
    }

    /// The ids now, sorted.
    pub fn now(&mut self) -> Vec<String> {
        let local = self.sessions.borrow_and_update().clone();
        let workers = self.workers.borrow_and_update().clone();
        let seen = self.seen.borrow_and_update().clone();
        let mut ids = here(&self.name, &local, &seen);
        for w in &workers {
            let asking = w.agents.iter().filter(|a| a.status == Status::Waiting);
            ids.extend(
                asking
                    .filter(|a| !lesley(&a.name))
                    .map(|a| ask(&w.name, a.pid)),
            );
        }
        ids.sort();
        ids
    }

    /// Returns once anything they're read from changes; never, once all of them are gone.
    pub async fn changed(&mut self) {
        tokio::select! {
            Ok(()) = self.sessions.changed() => {}
            Ok(()) = self.workers.changed() => {}
            Ok(()) = self.seen.changed() => {}
            else => std::future::pending().await,
        }
    }
}

/// This machine's agents' ids: questions and unread finishes.
fn here(name: &str, local: &[Session], seen: &Marks) -> Vec<String> {
    let mut ids = Vec::new();
    for s in local.iter().filter(|s| !lesley(&s.name)) {
        let done = crate::usage::done_at(s);
        if s.status == "waiting" {
            ids.push(ask(name, s.pid));
        } else if done > SANE_MS && done > seen.get(&s.pid).copied().unwrap_or(0) {
            ids.push(format!("done:{name}:{}:{done}", s.pid));
        }
    }
    ids
}

fn ask(host: &str, pid: u32) -> String {
    format!("ask:{host}:{pid}")
}

fn lesley(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case("lesley")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pid: u32, name: &str, status: &str, at: u64) -> Session {
        let json = format!(
            r#"{{"pid":{pid},"cwd":"/","name":"{name}","status":"{status}","statusUpdatedAt":{at}}}"#
        );
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn a_question_and_an_unread_finish_are_news_a_read_one_and_lesley_are_not() {
        let at = 1_765_000_000_000;
        let list = [
            session(1, "asks", "waiting", at),
            session(2, "done", "idle", at),
            session(3, "read", "idle", at),
            session(4, "busy", "busy", at),
            session(5, "LESLEY", "waiting", at),
        ];
        let seen = Marks::from([(2, at - 5), (3, at + 5)]);
        let want = ["ask:hub1:1".to_owned(), format!("done:hub1:2:{at}")];
        assert_eq!(here("hub1", &list, &seen), want);
    }
}
