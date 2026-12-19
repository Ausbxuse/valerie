//! Each agent's background shells still running, counted from its transcript: a shell starts
//! with a `tool_result` whose `toolUseResult` names a `backgroundTaskId` (`run_in_background`,
//! or a command moved to the background at its timeout) and ends with its queued task
//! notification (`background::ended`). Transcripts are read on from where they were last read,
//! and while an agent is idle with a shell running its transcript is watched, so the shell's end
//! is caught even with no turn after it.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use futures::StreamExt;
use inotify::WatchMask;
use serde_json::Value;

use super::follow::read_from;
use super::transcript::Entry;
use crate::notify::{self, Changes};

/// Every listed agent's transcript as read so far, and the watch on the idle ones with shells.
#[derive(Default)]
pub struct Shells {
    files: HashMap<PathBuf, Scan>,
    changes: Option<Changes>,
    watched: Vec<PathBuf>,
}

/// One transcript read up to `offset`: its running shells (call id → start, seconds since the
/// epoch).
#[derive(Default)]
struct Scan {
    offset: u64,
    running: HashMap<String, u64>,
}

impl Shells {
    /// The shells running in `transcript`; one started before `since` (the agent process's
    /// start, seconds since the epoch) died with an earlier process.
    pub fn count(&mut self, transcript: &Path, since: Option<u64>) -> u32 {
        let scan = self.files.entry(transcript.to_path_buf()).or_default();
        let len = std::fs::metadata(transcript).map_or(0, |m| m.len());
        if len < scan.offset {
            *scan = Scan::default();
        }
        if len > scan.offset {
            scan.read(&read_from(transcript, scan.offset));
        }
        let alive = |at: &&u64| since.is_none_or(|s| **at >= s);
        scan.running.values().filter(alive).count() as u32
    }

    /// Forgets the transcripts not in `listed`, and watches `idle` (transcripts of agents idle
    /// with a shell running) instead of the ones watched before.
    pub fn keep(&mut self, listed: &[PathBuf], idle: Vec<PathBuf>) {
        self.files.retain(|path, _| listed.contains(path));
        if idle == self.watched {
            return;
        }
        self.changes = None;
        if !idle.is_empty() {
            self.changes = notify::changes();
        }
        if let Some(changes) = &self.changes {
            for path in &idle {
                let _ = changes.watches().add(path, WatchMask::MODIFY);
            }
        }
        self.watched = idle;
    }

    /// Resolves when a watched transcript was written; never while none is watched.
    pub async fn changed(&mut self) {
        let Some(changes) = self.changes.as_mut() else {
            return std::future::pending().await;
        };
        if changes.next().await.is_none() {
            self.changes = None;
            std::future::pending().await
        }
    }
}

impl Scan {
    /// Reads the complete lines in `bytes` (a line still being written waits for next time).
    fn read(&mut self, bytes: &[u8]) {
        let Some(end) = bytes.iter().rposition(|&b| b == b'\n') else {
            return;
        };
        self.offset += end as u64 + 1;
        for line in bytes[..end].split(|&b| b == b'\n') {
            self.line(line);
        }
    }

    fn line(&mut self, line: &[u8]) {
        let has = |word: &[u8]| line.windows(word.len()).any(|w| w == word);
        let started = has(b"\"backgroundTaskId\"");
        if !started && !has(b"<task-notification>") {
            return;
        }
        let Ok(value) = serde_json::from_slice::<Value>(line) else {
            return;
        };
        if let Some(Entry::Result(id, ..)) = super::background::ended(&value) {
            self.running.remove(&id);
        } else if let Some(id) = started.then(|| shell_started(&value)).flatten() {
            self.running.insert(id, seconds(&value));
        }
    }
}

/// The call a line's `tool_result` started a background shell for.
fn shell_started(line: &Value) -> Option<String> {
    let task = line["toolUseResult"]["backgroundTaskId"].as_str()?;
    let blocks = line["message"]["content"].as_array()?;
    let result = blocks.iter().find(|b| b["type"] == "tool_result");
    let id = result?["tool_use_id"].as_str()?;
    (!task.is_empty()).then(|| id.to_owned())
}

/// The line's `timestamp` in seconds since the epoch; 0 without one.
fn seconds(line: &Value) -> u64 {
    let at = line["timestamp"].as_str();
    let at = at.and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
    at.map_or(0, |t| t.timestamp().max(0) as u64)
}

#[cfg(test)]
#[path = "shells_tests.rs"]
mod tests;

/// The shells running as `pid`'s children (Claude Code starts each background shell as a child
/// shell of its own process).
pub fn alive(pid: u32) -> u32 {
    let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) else {
        return 0;
    };
    let kids = tasks.flatten().flat_map(|t| {
        let list = std::fs::read_to_string(t.path().join("children")).unwrap_or_default();
        list.split_whitespace()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    });
    let shell = |kid: &String| {
        let comm = std::fs::read_to_string(format!("/proc/{kid}/comm")).unwrap_or_default();
        matches!(comm.trim(), "bash" | "zsh" | "sh" | "fish" | "dash")
    };
    kids.filter(shell).count() as u32
}
