//! Recent thread messages on disk. Only a live stream can supply questions or queued prompts.
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, mpsc};
use std::time::Duration;

use sha2::{Digest, Sha256};
use valerie_proto::{Agent, Message};

use super::state::{Agents, SEEN};

const STALE: Duration = Duration::from_secs(14 * 24 * 3600);

fn dir() -> PathBuf {
    crate::shim::setup::state_dir().join("left")
}

/// Separate servers, machines and projects even when a process number gets reused.
/// No server-provided name is ever a path component.
pub(super) fn file(agent: &Agent) -> PathBuf {
    let key = (
        if crate::standalone::enabled() {
            "local".into()
        } else {
            crate::client::base()
        },
        &agent.host,
        agent.pid,
        &agent.cwd,
        &agent.name,
    );
    let hash = Sha256::digest(serde_json::to_vec(&key).expect("agent key"));
    dir().join(format!("{hash:x}.json"))
}

fn stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age > STALE)
}

pub(super) fn load(path: &Path) -> Option<Vec<Message>> {
    if stale(path) {
        return None;
    }
    let messages: Vec<Message> = serde_json::from_slice(&std::fs::read(path).ok()?).ok()?;
    (messages.len() <= SEEN).then_some(messages)
}

fn prepare() -> std::io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir())?;
    for entry in std::fs::read_dir(dir())?.flatten() {
        let path = entry.path();
        let key = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or_default();
        if path.extension().is_some_and(|e| e == "json")
            && key.len() == 64
            && key.bytes().all(|b| b.is_ascii_hexdigit())
            && stale(&path)
        {
            let _ = std::fs::remove_file(path);
        }
    }
    Ok(())
}

/// One ordered writer keeps serialization and file I/O off the UI thread.
static WRITER: LazyLock<mpsc::Sender<(PathBuf, Vec<Message>)>> = LazyLock::new(|| {
    let (tx, rx) = mpsc::channel::<(PathBuf, Vec<Message>)>();
    std::thread::spawn(move || {
        if let Err(e) = prepare() {
            eprintln!("valerie: opening thread cache: {e}");
            return;
        }
        for (path, messages) in rx {
            if let Ok(text) = serde_json::to_string(&messages)
                && let Err(e) = crate::session::store::write(&path, &text)
            {
                eprintln!("valerie: keeping {}: {e}", path.display());
            }
        }
    });
    tx
});

pub(super) fn save(state: &Agents) {
    if !state.awaiting
        && let Some(agent) = state.agent()
    {
        let from = state.messages.len().saturating_sub(SEEN);
        let _ = WRITER.send((file(agent), state.messages[from..].to_vec()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_private_to_a_host_and_project() {
        let mut a = Agent {
            host: "/tmp/../gpu-001".into(),
            pid: 123,
            name: "conf".into(),
            cwd: "/work".into(),
            status: valerie_proto::Status::Idle,
            last: Vec::new(),
        };
        let first = file(&a);
        assert_eq!(first.parent(), Some(dir().as_path()));
        a.cwd.push_str("/other");
        assert_ne!(first, file(&a));
        let other = file(&a);
        a.host = "hub1".into();
        assert_ne!(other, file(&a));
    }
}
