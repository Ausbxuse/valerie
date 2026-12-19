//! `GET /shells/output?path=`: the end of a background shell's output file (only Claude Code's
//! own, under `/tmp/claude-<uid>/`), escapes stripped, sent on connect and again each time
//! inotify says the file was written.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use axum::extract::Query;
use axum::response::IntoResponse;
use futures::StreamExt;
use inotify::WatchMask;
use serde::Deserialize;
use valerie_proto::Event;

use crate::notify::{self, Changes};

/// The lines and bytes of the file's end that are sent.
const TAIL_LINES: usize = 40;
const TAIL_BYTES: u64 = 8 * 1024;
/// A burst of writes is read once this long after its first.
const SETTLE: Duration = Duration::from_millis(150);

#[derive(Deserialize)]
pub struct Want {
    path: PathBuf,
}

/// `GET SHELL_OUTPUT`: `ShellOutput` events while the client listens; silent for a file it may
/// not read.
pub async fn stream(Query(want): Query<Want>) -> impl IntoResponse {
    let path = allowed(&want.path, unsafe { libc::getuid() }).then_some(want.path);
    let changes = path.as_ref().and_then(|p| {
        let changes = notify::changes()?;
        changes.watches().add(p, WatchMask::MODIFY).ok()?;
        Some(changes)
    });
    let start = Follow {
        path,
        changes,
        last: None,
        read: false,
    };
    crate::sse(futures::stream::unfold(start, Follow::next))
}

/// One client's file: its watch and the end last sent.
struct Follow {
    path: Option<PathBuf>,
    changes: Option<Changes>,
    last: Option<String>,
    read: bool,
}

impl Follow {
    /// The file's end once on connect, then each time a write changed it.
    async fn next(mut self) -> Option<(Event, Self)> {
        loop {
            if std::mem::replace(&mut self.read, true) {
                self.changed().await;
                tokio::time::sleep(SETTLE).await;
            }
            let path = self.path.clone()?;
            let end = tokio::task::spawn_blocking(move || tail(&path))
                .await
                .ok()?;
            if end.is_some() && end != self.last {
                self.last.clone_from(&end);
                return Some((Event::ShellOutput(end?), self));
            }
        }
    }

    /// Resolves when the file was written; never when it isn't watched.
    async fn changed(&mut self) {
        let Some(changes) = self.changes.as_mut() else {
            return std::future::pending().await;
        };
        if changes.next().await.is_none() {
            self.changes = None;
            std::future::pending().await
        }
    }
}

/// Only Claude Code's task output files: `/tmp/claude-<uid>/…/<task>.output`, plainly named.
fn allowed(path: &Path, uid: u32) -> bool {
    let root = PathBuf::from(format!("/tmp/claude-{uid}"));
    let plain = path
        .components()
        .all(|c| matches!(c, Component::RootDir | Component::Normal(_)));
    let output = path.extension().is_some_and(|e| e == "output");
    plain && output && path.starts_with(&root) && path != root
}

/// The file's last lines, as a terminal would have left them; `None` when it can't be read.
fn tail(path: &Path) -> Option<String> {
    use std::io::{Read, Seek, SeekFrom};
    let mut file = std::fs::File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    let from = size.saturating_sub(TAIL_BYTES);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut raw = Vec::new();
    file.take(TAIL_BYTES).read_to_end(&mut raw).ok()?;
    Some(shown(&String::from_utf8_lossy(&raw), from > 0))
}

/// `text` without escapes, each line as its last carriage return left it, the last
/// `TAIL_LINES`; `cut`: the first line is a part.
fn shown(text: &str, cut: bool) -> String {
    let plain = strip(text);
    let mut lines: Vec<&str> = plain
        .split('\n')
        .map(|l| l.trim_end_matches('\r'))
        .map(|l| l.rsplit('\r').next().unwrap_or(l))
        .collect();
    if cut && lines.len() > 1 {
        lines.remove(0);
    }
    if lines.last() == Some(&"") {
        lines.pop();
    }
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

/// `text` without its terminal escapes: CSI (`ESC [ … final`), OSC (`ESC ] … BEL` or
/// `ESC \`), and any other two-byte one.
fn strip(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\x1b' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('[') => while chars.next().is_some_and(|c| !('@'..='~').contains(&c)) {},
            Some(']') => {
                while let Some(c) = chars.next() {
                    if c == '\x07' || (c == '\x1b' && chars.next_if_eq(&'\\').is_some()) {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
#[path = "shell_output_tests.rs"]
mod tests;
