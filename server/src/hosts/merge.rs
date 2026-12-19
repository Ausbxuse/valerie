//! `GET /agents`: this machine's agents and every worker's as one list, each tagged with its
//! host; on a hub each list follows the machines' state (`Event::Hosts`).

use futures::{Stream, StreamExt};
use valerie_proto::{Agent, Event};

use super::Worker;
use crate::agents::list::Session;
use crate::AppState;

/// The events now and after every change, here or on a worker.
pub fn events(state: &AppState) -> impl Stream<Item = Event> {
    let name = state.hosts.name.clone();
    let start = (state.sessions.clone(), state.hosts.workers.clone(), true);
    let frames = futures::stream::unfold(start, move |(mut here, mut there, first)| {
        let name = name.clone();
        async move {
            if !first {
                tokio::select! {
                    changed = here.changed() => changed.ok()?,
                    changed = there.changed() => changed.ok()?,
                }
            }
            let local = here.borrow_and_update().clone();
            let workers = there.borrow_and_update().clone();
            Some((frame(&name, &local, workers), (here, there, false)))
        }
    });
    frames.flat_map(futures::stream::iter)
}

/// One update: this machine first, then every worker.
pub fn frame(name: &str, local: &[Session], workers: Vec<Worker>) -> Vec<Event> {
    let agents = local.iter().map(|session| Agent {
        host: name.to_owned(),
        ..session.agent()
    });
    let here = Worker {
        name: name.to_owned(),
        up: true,
        agents: agents.collect(),
    };
    valerie_proto::hosts::frame(std::iter::once(here).chain(workers).collect())
}
