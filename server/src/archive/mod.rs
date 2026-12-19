//! The archive: every past Claude Code session on this machine, indexed in memory as its
//! transcript changes (inotify, no timer), for `GET /past`'s list and its search across them.

mod head;
mod hit;
mod index;
mod transcript;
mod watch;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tokio::sync::watch as signal;
use valerie_proto::past::Pasts;

use index::Index;

/// The index, shared by the watcher that keeps it and the requests that read it.
#[derive(Clone)]
pub struct Archive {
    index: Arc<Mutex<Index>>,
    /// Becomes true once the first reading of every transcript is done.
    ready: signal::Receiver<bool>,
    /// Kept by a watcher (else each search finds the transcripts again first).
    watched: Arc<std::sync::atomic::AtomicBool>,
}

impl Archive {
    /// Must run inside the tokio runtime: starts indexing `claude`'s transcripts.
    pub fn start(claude: PathBuf) -> Archive {
        watch::start(claude)
    }

    /// The past sessions newest first; with words, those with a message holding them all.
    pub async fn find(&self, query: &str) -> Pasts {
        let _ = self.ready.clone().wait_for(|r| *r).await;
        let (index, q) = (self.index.clone(), query.to_owned());
        let watched = self.watched.load(std::sync::atomic::Ordering::Relaxed);
        let job = tokio::task::spawn_blocking(move || {
            let mut index = index.lock().unwrap_or_else(|e| e.into_inner());
            if !watched {
                index.rescan();
            }
            index.find(&q)
        });
        job.await.unwrap_or_default()
    }
}
