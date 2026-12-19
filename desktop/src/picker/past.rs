//! The past sessions go to anything offers (`!`): every machine's Claude Code transcripts as
//! rows (title, project and first prompt, host and how long ago), fetched on a thread, found by
//! their text (archive search: the matching message's line first, then title and project),
//! previewed; Enter resumes one (`claude --resume` in a new tmux window on its host).

use valerie_proto::launch::{Launch, Launched, Projects, Runtime};
use valerie_proto::past::{Past, Pasts, Preview};
use valerie_proto::{AgentId, routes};

use super::item::{Go, Item, Kind, tilde};
use crate::client;
use crate::warm::Kept;

/// The past sessions as last read: what the sheet opens with.
pub static KEPT: Kept<(), Vec<Past>> = Kept::empty();

/// Every past session; blocks.
pub fn read() -> Result<Vec<Past>, String> {
    matching("")
}

/// Reads the past sessions ahead of the first sheet (blocks).
pub fn warm() {
    if let Ok(pasts) = read() {
        KEPT.put((), pasts);
    }
}

/// The rows of the sessions whose text holds every word of `words` (all with none); blocks.
pub fn find(words: &str) -> Result<Vec<Item>, String> {
    matching(words).map(rows)
}

fn matching(words: &str) -> Result<Vec<Past>, String> {
    let path = valerie_proto::past::find(words);
    let pasts: Pasts = serde_json::from_str(&client::get(&path)?).map_err(|e| e.to_string())?;
    Ok(pasts.items)
}

pub fn rows(pasts: Vec<Past>) -> Vec<Item> {
    let now = now();
    pasts.into_iter().map(|p| item(p, now)).collect()
}

/// `p`'s last messages, from the machine it ran on; blocks.
pub fn preview(p: &Past) -> Result<Preview, String> {
    let path = routes::on(&p.host, &routes::PAST_ONE.replace("{session}", &p.session));
    serde_json::from_str(&client::get(&path)?).map_err(|e| e.to_string())
}

fn now() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_secs())
}

/// A past session's row: its title (else its first prompt), its project and first prompt, and
/// its host and how long ago it last changed.
pub fn item(p: Past, now: u64) -> Item {
    let project = p.cwd.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    let project = if project.is_empty() {
        tilde(&p.cwd)
    } else {
        project.to_owned()
    };
    let (label, detail) = match (p.hit.is_empty(), p.title.is_empty()) {
        (false, true) => (p.hit.clone(), format!("{} · {project}", p.prompt)),
        (false, false) => (p.hit.clone(), format!("{} · {project}", p.title)),
        (true, true) => (p.prompt.clone(), project),
        (true, false) => (p.title.clone(), format!("{project} · {}", p.prompt)),
    };
    let go = match p.hit.is_empty() {
        true => Go::Resume(Box::new(p.clone())),
        false => Go::Read(Box::new(p.clone())),
    };
    let mut it = Item::new(Kind::Past, label, detail, go);
    let ago = ago(now.saturating_sub(p.updated));
    it.trail = match p.host.is_empty() {
        true => ago,
        false => format!("{} · {ago}", p.host),
    };
    it
}

/// `secs` as the rows say it: "now", "5 m ago", "3 h ago", "2 d ago".
pub fn ago(secs: u64) -> String {
    match secs {
        0..60 => "now".into(),
        60..3600 => format!("{} m ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        _ => format!("{} d ago", secs / 86_400),
    }
}

/// Resumes `p` in a new window where it ran, on its host: the agent it became once listed, or
/// why it failed.
pub fn resume(p: &Past) -> Result<Option<AgentId>, String> {
    let task = Launch {
        cwd: p.cwd.clone(),
        runtime: Runtime::Claude,
        prompt: String::new(),
        resume: Some(p.session.clone()),
    };
    let body = serde_json::to_value(task).expect("tasks serialize");
    let launched = client::post(&routes::on(&p.host, routes::LAUNCH), body)?;
    let launched: Launched = serde_json::from_str(&launched).map_err(|e| e.to_string())?;
    let host = match p.host.is_empty() {
        false => p.host.clone(),
        true => {
            serde_json::from_str::<Projects>(&client::get(routes::PROJECTS)?)
                .map_err(|e| e.to_string())?
                .host
        }
    };
    Ok(launched.pid.map(|pid| AgentId { host, pid }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_past_session_reads_as_a_row() {
        let p = Past {
            session: "aa".into(),
            cwd: "/home/u/src/valerie".into(),
            title: "Spring never settles".into(),
            prompt: "Why does idle still request frames?".into(),
            updated: 1000,
            messages: 4,
            host: "gpu-001".into(),
            hit: String::new(),
        };
        let it = item(p.clone(), 1000 + 7200);
        assert_eq!(it.label, "Spring never settles");
        assert_eq!(it.detail, "valerie · Why does idle still request frames?");
        assert_eq!(
            (it.trail.as_str(), it.kind),
            ("gpu-001 · 2 h ago", Kind::Past)
        );
        let bare = item(
            Past {
                title: String::new(),
                ..p.clone()
            },
            1030,
        );
        assert_eq!(
            (bare.label.as_str(), bare.detail.as_str()),
            ("Why does idle still request frames?", "valerie")
        );
        assert_eq!(
            (ago(59), ago(300), ago(200_000)),
            ("now".into(), "5 m ago".into(), "2 d ago".into())
        );
        let found = item(
            Past {
                hit: "…why idle still requests frames…".into(),
                ..p
            },
            1000,
        );
        assert_eq!(
            (found.label.as_str(), found.detail.as_str()),
            (
                "…why idle still requests frames…",
                "Spring never settles · valerie"
            )
        );
        assert!(matches!(found.go, Go::Read(_)) && matches!(it.go, Go::Resume(_)));
    }
}
