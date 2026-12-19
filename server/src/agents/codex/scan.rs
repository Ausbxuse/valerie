//! Codex's files on disk: the rollout folders (`sessions/YYYY/MM/DD`), each rollout's first line
//! (its thread id and folder, read once per file) and the thread names in `session_index.jsonl`.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::find::{is_rollout, Head};

/// How deep the dated folders go under `sessions`.
const DEPTH: usize = 3;

/// `sessions` and every folder under it, down to the day folders.
pub fn dirs(sessions: &Path) -> Vec<PathBuf> {
    let mut out = vec![sessions.to_path_buf()];
    let mut level = vec![sessions.to_path_buf()];
    for _ in 0..DEPTH {
        level = level.iter().flat_map(|d| children(d, true)).collect();
        out.extend(level.iter().cloned());
    }
    out
}

/// Every rollout's head, the ones in `known` kept (a rollout's first line never changes) with
/// their last write brought up to date.
pub fn heads(sessions: &Path, mut known: HashMap<PathBuf, Head>) -> HashMap<PathBuf, Head> {
    let days = dirs(sessions);
    let files = days.iter().flat_map(|d| children(d, false));
    files
        .filter(|f| is_rollout(f))
        .filter_map(|f| {
            let modified = modified(&f)?;
            let head = match known.remove(&f) {
                Some(head) => head,
                None => head(&f)?,
            };
            Some((f, Head { modified, ..head }))
        })
        .collect()
}

/// The thread names Codex keeps (`{"id", "thread_name"}` lines, a later line renaming).
pub fn names(home: &Path) -> HashMap<String, String> {
    let text = std::fs::read_to_string(home.join("session_index.jsonl")).unwrap_or_default();
    text.lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let name = v["thread_name"].as_str().filter(|n| !n.is_empty())?;
            Some((v["id"].as_str()?.to_owned(), name.to_owned()))
        })
        .collect()
}

/// A rollout's `session_meta` line: its thread id and folder.
fn head(path: &Path) -> Option<Head> {
    let mut first = String::new();
    BufReader::new(std::fs::File::open(path).ok()?)
        .read_line(&mut first)
        .ok()?;
    let line: serde_json::Value = serde_json::from_str(&first).ok()?;
    let meta = &line["payload"];
    Some(Head {
        id: meta["id"].as_str()?.to_owned(),
        cwd: meta["cwd"].as_str().unwrap_or("").to_owned(),
        modified: 0,
    })
}

fn children(dir: &Path, folders: bool) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir() == folders))
        .map(|e| e.path())
        .collect()
}

fn modified(path: &Path) -> Option<u64> {
    let at = std::fs::metadata(path).ok()?.modified().ok()?;
    Some(at.duration_since(UNIX_EPOCH).ok()?.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn heads_and_names_from_disk() {
        let home = std::env::temp_dir().join(format!("valerie-codex-scan-{}", std::process::id()));
        let day = home.join("sessions/2026/12/14");
        std::fs::create_dir_all(&day).unwrap();
        let meta = r#"{"timestamp":"2026-12-14T10:00:00.000Z","type":"session_meta","payload":{"id":"t1","cwd":"/w/a"}}"#;
        std::fs::write(
            day.join("rollout-2026-12-14T10-00-00-t1.jsonl"),
            format!("{meta}\n"),
        )
        .unwrap();
        std::fs::write(day.join("notes.txt"), "x").unwrap();
        let index =
            "{\"id\":\"t1\",\"thread_name\":\"Old\"}\n{\"id\":\"t1\",\"thread_name\":\"Fix it\"}\n";
        std::fs::write(home.join("session_index.jsonl"), index).unwrap();
        let heads = heads(&home.join("sessions"), HashMap::new());
        let got: Vec<(&str, &str)> = heads
            .values()
            .map(|h| (h.id.as_str(), h.cwd.as_str()))
            .collect();
        assert_eq!(got, [("t1", "/w/a")]);
        assert_eq!(dirs(&home.join("sessions")).len(), 4);
        assert_eq!(names(&home)["t1"], "Fix it");
        std::fs::remove_dir_all(&home).unwrap();
    }
}
