//! Past sessions: every Claude Code transcript under `~/.claude/projects/<dir>/<session>.jsonl`
//! (`GET /past` lists them from the archive's index, `?q=` finds words in their messages) and
//! its last messages (`GET /past/{session}`). Read-only: the transcripts are never written.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::StatusCode;
use axum::Json;
use serde::Deserialize;
use valerie_proto::past::{Pasts, Preview};
use valerie_proto::Role;

use super::transcript::{conversation, Tail};
use crate::AppState;

/// Messages a preview holds.
const PREVIEW: usize = 24;

#[derive(Deserialize)]
pub struct Find {
    #[serde(default)]
    q: String,
}

/// Whether a project folder's file of this name is a session's transcript (not a subagent's).
pub fn is_transcript(name: &str) -> bool {
    name.ends_with(".jsonl") && !name.starts_with("agent-")
}

/// Every transcript (not a subagent's), newest first, with when it last changed.
pub fn transcripts(claude: &Path) -> Vec<(PathBuf, u64)> {
    let mut out: Vec<(PathBuf, SystemTime)> = Vec::new();
    let Ok(dirs) = std::fs::read_dir(claude.join("projects")) else {
        return Vec::new();
    };
    for dir in dirs.flatten() {
        let Ok(files) = std::fs::read_dir(dir.path()) else {
            continue;
        };
        for f in files.flatten() {
            let path = f.path();
            if !is_transcript(&f.file_name().to_string_lossy()) {
                continue;
            }
            let at = f.metadata().ok().and_then(|m| m.modified().ok());
            out.push((path, at.unwrap_or(UNIX_EPOCH)));
        }
    }
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let secs = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    out.into_iter().map(|(p, t)| (p, secs(t))).collect()
}

/// The last messages of `session` (`whole`: every message, steps too, for reading it), or
/// `None` when no transcript has that id.
pub fn preview(claude: &Path, session: &str, whole: bool) -> Option<Preview> {
    let ok = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if session.is_empty() || !session.chars().all(ok) {
        return None;
    }
    let file = format!("{session}.jsonl");
    let (path, _) = transcripts(claude)
        .into_iter()
        .find(|(p, _)| p.file_name().is_some_and(|n| *n == *file))?;
    let mut bytes = std::fs::read(path).ok()?;
    bytes.push(b'\n');
    let (_, said) = Tail::whole(&bytes);
    let mut messages = conversation(said);
    if whole {
        return Some(Preview { messages });
    }
    messages.retain(|m| matches!(m.role, Role::User | Role::Assistant) && m.tool.is_none());
    let from = messages.len().saturating_sub(PREVIEW);
    Some(Preview {
        messages: messages.split_off(from),
    })
}

/// `GET /past`: this machine's and every worker's.
pub async fn past(State(state): State<AppState>, Query(find): Query<Find>) -> Json<Pasts> {
    Json(crate::hosts::past::gather(&state, &find.q).await)
}

#[derive(Deserialize)]
pub struct Whole {
    #[serde(default)]
    whole: bool,
}

/// `GET /past/{session}` (`?whole=true`: every message): 404 for an unknown session.
pub async fn past_one(
    State(state): State<AppState>,
    UrlPath(session): UrlPath<String>,
    Query(w): Query<Whole>,
) -> Result<Json<Preview>, StatusCode> {
    let claude = state.config.claude_dir.clone();
    let job = tokio::task::spawn_blocking(move || preview(&claude, &session, w.whole));
    let found = job.await.ok().flatten();
    found.map(Json).ok_or(StatusCode::NOT_FOUND)
}
