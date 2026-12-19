//! Follows one worker's `GET /agents` stream: its agents while the stream lasts, down and empty
//! while it doesn't, reconnecting with a growing pause.

use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt;
use tokio::sync::watch;
use valerie_proto::{routes, Agent, Event};

use super::{client, Worker};

const FIRST_PAUSE: Duration = Duration::from_secs(1);
const LONGEST_PAUSE: Duration = Duration::from_secs(30);

type Workers = Arc<watch::Sender<Vec<Worker>>>;

/// Runs as long as the server.
pub async fn follow(tx: Workers, at: usize, url: String) {
    let mut pause = FIRST_PAUSE;
    loop {
        if listen(&tx, at, &url).await {
            pause = FIRST_PAUSE;
        }
        set(&tx, at, false, Vec::new());
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(LONGEST_PAUSE);
    }
}

/// Reads the stream until it ends; whether it connected at all.
async fn listen(tx: &Workers, at: usize, url: &str) -> bool {
    let Some(mut events) = client::events(url, routes::AGENTS).await else {
        return false;
    };
    while let Some(event) = events.next().await {
        if let Event::Agents(agents) = event {
            set(tx, at, true, agents);
        }
    }
    true
}

fn set(tx: &Workers, at: usize, up: bool, mut agents: Vec<Agent>) {
    tx.send_if_modified(|workers| {
        let worker = &mut workers[at];
        for agent in &mut agents {
            agent.host = worker.name.clone();
        }
        let changed = worker.up != up || worker.agents != agents;
        worker.up = up;
        worker.agents = agents;
        changed
    });
}
