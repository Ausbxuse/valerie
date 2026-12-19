//! The archive index's tests: transcripts growing, rewritten, removed, headless, and the
//! watcher keeping up.

use std::io::Write;
use std::time::Duration;

use serde_json::json;

use super::*;
use crate::archive::Archive;

fn claude(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("valerie-archive-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("projects/-home-u-src")).unwrap();
    dir
}

fn said(kind: &str, text: &str) -> String {
    let line = json!({"type": kind, "cwd": "/home/u/src", "message": {"content": text}});
    format!("{line}\n")
}

fn append(path: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

fn sessions(index: &Index, query: &str) -> Vec<(String, String)> {
    let found = index.find(query).items.into_iter();
    found.map(|p| (p.session, p.hit)).collect()
}

#[test]
fn the_index_reads_on_as_a_transcript_grows_and_forgets_it_when_gone() {
    let dir = claude("grow");
    let a = dir.join("projects/-home-u-src/a.jsonl");
    let b = dir.join("projects/-home-u-src/b.jsonl");
    append(&a, &said("user", "Make the drawer settle"));
    append(
        &b,
        &format!("{}{{\"type\":\"assistant\"", said("user", "other")),
    );
    let mut index = Index::new(dir.clone());
    index.rescan();
    let all = index.find("").items;
    assert_eq!(all.len(), 2);
    assert_eq!(
        all.iter().find(|p| p.session == "a").unwrap().cwd,
        "/home/u/src"
    );
    assert!(sessions(&index, "damping").is_empty());

    // a reply written, and the half-written line finished
    append(&a, &said("assistant", "Damping 0.35 settles it"));
    append(&b, ",\"message\":{\"content\":\"damping too\"}}\n");
    index.touched(&a);
    index.touched(&b);
    let mut hits = sessions(&index, "DAMPING settles");
    assert_eq!(hits, [("a".into(), "Damping 0.35 settles it".into())]);
    hits = sessions(&index, "damping");
    assert_eq!(hits.len(), 2);
    assert_eq!(
        index.find("").items.iter().map(|p| p.messages).sum::<u32>(),
        4
    );

    // rewritten shorter: read again from the start
    std::fs::write(&a, said("user", "fresh start")).unwrap();
    index.touched(&a);
    assert_eq!(sessions(&index, "fresh").len(), 1);
    assert!(sessions(&index, "settles").is_empty());

    std::fs::remove_file(&a).unwrap();
    index.touched(&a);
    index.touched(&dir.join("history.jsonl"));
    assert_eq!(index.find("").items.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn headless_runs_and_tool_words_are_not_found() {
    let dir = claude("headless");
    let p = dir.join("projects/-home-u-src");
    let sdk = json!({"type": "user", "entrypoint": "sdk-cli", "message": {"content": "grep"}});
    append(&p.join("sdk.jsonl"), &format!("{sdk}\n"));
    let tool = json!({"type": "user", "message": {"content": [
        {"type": "tool_result", "content": "grep in a tool"}]}});
    append(&p.join("tool.jsonl"), &format!("{tool}\n"));
    append(&p.join("agent-x.jsonl"), &said("user", "grep"));
    let mut index = Index::new(dir.clone());
    index.rescan();
    let listed: Vec<_> = sessions(&index, "").into_iter().map(|s| s.0).collect();
    assert_eq!(listed, ["tool"]);
    assert!(sessions(&index, "grep").is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn the_watcher_keeps_the_index_as_transcripts_are_written() {
    let dir = claude("watch");
    let a = dir.join("projects/-home-u-src/a.jsonl");
    append(&a, &said("user", "first words"));
    let archive = Archive::start(dir.clone());
    assert_eq!(archive.find("first").await.items.len(), 1);
    append(&a, &said("assistant", "later words"));
    let fresh = dir.join("projects/-home-u-new");
    std::fs::create_dir_all(&fresh).unwrap();
    append(&fresh.join("n.jsonl"), &said("user", "later still"));
    for _ in 0..100 {
        if archive.find("later").await.items.len() == 2 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert_eq!(archive.find("later").await.items.len(), 2);
    let _ = std::fs::remove_dir_all(&dir);
}
