//! An agent's running subagents for the rail's bar: Claude Code keeps each one's transcript in
//! `<session>/subagents/agent-<id>.jsonl` beside a `.meta.json` (its task's description, and
//! `"finished": true` once it ends). A running one's tool calls are counted in its transcript.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::Deserialize;
use valerie_proto::status::Subs;

#[derive(Deserialize)]
struct Meta {
    #[serde(default)]
    description: String,
    #[serde(default, rename = "toolUseId")]
    tool_use_id: String,
    #[serde(default, rename = "agentType")]
    agent_type: String,
    #[serde(default)]
    finished: bool,
}

/// The folder holding the subagents of the conversation in `transcript`.
pub fn dir(transcript: &Path) -> PathBuf {
    transcript.with_extension("").join("subagents")
}

/// The running subagents of the conversation in `transcript`; none when none runs. A subagent
/// cannot outlive the agent process that started it: one last written before `since` (the
/// process's start, seconds since the epoch) died unfinished with an earlier process (a killed
/// or restarted session never marks its subagents `finished`).
pub fn read(transcript: &Path, since: Option<u64>) -> Option<Subs> {
    let mut running: Vec<(u64, u32, String)> = Vec::new();
    for entry in std::fs::read_dir(dir(transcript)).ok()?.flatten() {
        let path = entry.path();
        let Some(log) = path.to_str().and_then(|p| p.strip_suffix(".meta.json")) else {
            continue;
        };
        let meta = std::fs::read_to_string(&path).ok();
        let Some(meta) = meta.and_then(|m| serde_json::from_str::<Meta>(&m).ok()) else {
            continue;
        };
        if meta.finished {
            continue;
        }
        let log = PathBuf::from(format!("{log}.jsonl"));
        if since.is_some_and(|at| written_secs(&log).is_some_and(|w| w < at)) {
            continue;
        }
        let text = std::fs::read_to_string(&log).unwrap_or_default();
        let task = match meta.description.is_empty() {
            true => called(transcript, &meta.tool_use_id).unwrap_or(meta.agent_type),
            false => meta.description,
        };
        running.push((born_ms(&log), tool_calls(&text), task));
    }
    running.sort();
    let busiest = running.iter().max_by_key(|r| r.1)?.2.clone();
    Some(Subs {
        tools: running.iter().map(|r| r.1).collect(),
        busiest,
        since_ms: running.first().map_or(0, |r| r.0),
    })
}

/// The description the Task call `id` gave, read from the conversation's transcript (a meta
/// file without one).
fn called(transcript: &Path, id: &str) -> Option<String> {
    let text = std::fs::read_to_string(transcript).ok()?;
    let needle = format!("\"id\":\"{id}\"");
    let line = text.lines().rev().find(|l| l.contains(&needle))?;
    let value: serde_json::Value = serde_json::from_str(line).ok()?;
    let calls = value["message"]["content"].as_array()?;
    let call = calls.iter().find(|c| c["id"] == id)?;
    call["input"]["description"].as_str().map(str::to_owned)
}

/// Tool calls in a transcript's text: its assistant entries' `tool_use` blocks.
fn tool_calls(text: &str) -> u32 {
    text.matches("\"type\":\"tool_use\"").count() as u32
}

/// When a file was made (else last written), in ms since the Unix epoch.
fn born_ms(path: &Path) -> u64 {
    let meta = std::fs::metadata(path).ok();
    let at = meta.and_then(|m| m.created().or_else(|_| m.modified()).ok());
    at.and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// When `path` was last written, in seconds since the epoch.
fn written_secs(path: &Path) -> Option<u64> {
    let at = std::fs::metadata(path).and_then(|m| m.modified()).ok()?;
    at.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_subagents_count_and_the_busiest_task() {
        let root = std::env::temp_dir().join(format!("valerie-subs-{}", std::process::id()));
        let transcript = root.join("s1.jsonl");
        let subs = dir(&transcript);
        std::fs::create_dir_all(&subs).unwrap();
        assert_eq!(read(&transcript, None), None, "none yet");
        let call = r#"{"message":{"content":[{"type":"tool_use","name":"Read"}]}}"#;
        let write = |id: &str, meta: &str, calls: usize| {
            std::fs::write(subs.join(format!("agent-{id}.meta.json")), meta).unwrap();
            let log: String = (0..calls).map(|_| format!("{call}\n")).collect();
            std::fs::write(subs.join(format!("agent-{id}.jsonl")), log).unwrap();
        };
        let task = r#"{"message":{"content":[{"type":"tool_use","id":"t1","input":{"description":"Find the list"}}]}}"#;
        std::fs::write(&transcript, format!("{task}\n")).unwrap();
        write("a", r#"{"toolUseId":"t1","agentType":"Explore"}"#, 2);
        write("b", r#"{"description":"Find the tests"}"#, 5);
        write("c", r#"{"description":"Done one","finished":true}"#, 9);
        let got = read(&transcript, None).unwrap();
        let mut tools = got.tools.clone();
        tools.sort();
        assert_eq!(
            (tools, got.busiest.as_str()),
            (vec![2, 5], "Find the tests")
        );
        assert!(got.since_ms > 0);
        assert_eq!(called(&transcript, "t1").as_deref(), Some("Find the list"));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn subagents_left_unfinished_by_an_earlier_process_are_not_running() {
        let root = std::env::temp_dir().join(format!("valerie-subs-dead-{}", std::process::id()));
        let transcript = root.join("s1.jsonl");
        let subs = dir(&transcript);
        std::fs::create_dir_all(&subs).unwrap();
        std::fs::write(
            subs.join("agent-a.meta.json"),
            r#"{"description":"Coherent scroll"}"#,
        )
        .unwrap();
        std::fs::write(subs.join("agent-a.jsonl"), "").unwrap();
        let written = written_secs(&subs.join("agent-a.jsonl")).unwrap();
        assert!(
            read(&transcript, Some(written)).is_some(),
            "written since the agent started: runs"
        );
        assert_eq!(
            read(&transcript, Some(written + 1)),
            None,
            "the agent restarted since: dead"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }
}
