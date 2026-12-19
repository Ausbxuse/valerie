//! What the app holds, as it is saved between runs: every window in rail order (`Win`) and which
//! is shown, each agent's unsent draft and its place in the thread; to and from JSON (no gpui,
//! no I/O). A file of the one-window format comes back as one window.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use valerie_proto::AgentId;

use super::win::agent_of;
pub use super::win::{Col, Kind, Win, window_host};

/// The file's format; version 1 (one window) is read as one window, any other ignored.
const VERSION: u64 = 2;

/// Where a thread was left scrolled up: the row at the view's top and how far into it (px).
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub key: String,
    pub into: f32,
}

/// Each agent's kept place ("host pid" keys).
pub type Places = BTreeMap<(String, u32), Kept>;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// The windows in rail order.
    pub windows: Vec<Win>,
    /// The shown window's place in `windows`.
    pub shown: usize,
    /// Unsent composer text by agent ("host pid" keys keep the order stable).
    pub drafts: BTreeMap<(String, u32), String>,
    pub places: Places,
}

impl Session {
    /// Keeps an agent's draft; an empty one is dropped.
    pub fn set_draft(&mut self, id: &AgentId, text: String) {
        let key = (id.host.clone(), id.pid);
        if text.is_empty() {
            self.drafts.remove(&key);
        } else {
            self.drafts.insert(key, text);
        }
    }

    /// Takes an agent's draft out (it goes into the composer).
    pub fn take_draft(&mut self, id: &AgentId) -> String {
        let key = (id.host.clone(), id.pid);
        self.drafts.remove(&key).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        let windows: Vec<Value> = self.windows.iter().map(Win::json).collect();
        let drafts: Vec<Value> = (self.drafts.iter())
            .map(|((host, pid), text)| json!({ "host": host, "pid": pid, "text": text }))
            .collect();
        let places: Vec<Value> = (self.places.iter())
            .map(|((host, pid), k)| json!({ "host": host, "pid": pid, "key": k.key, "into": k.into }))
            .collect();
        let v = json!({ "version": VERSION, "windows": windows, "shown": self.shown,
            "drafts": drafts, "places": places });
        serde_json::to_string_pretty(&v).unwrap_or_default()
    }

    /// The saved session; None for a broken file or one of another version.
    pub fn from_json(text: &str) -> Option<Session> {
        let v: Value = serde_json::from_str(text).ok()?;
        let windows = match v["version"].as_u64() {
            Some(1) => vec![Win::of(&v)?],
            Some(VERSION) => (v["windows"].as_array()?.iter())
                .map(Win::of)
                .collect::<Option<Vec<_>>>()?,
            _ => return None,
        };
        let mut drafts = BTreeMap::new();
        for d in v["drafts"].as_array().into_iter().flatten() {
            let (id, text) = (agent_of(d)?, d["text"].as_str()?);
            drafts.insert((id.host, id.pid), text.to_string());
        }
        let mut places = Places::new();
        for p in v["places"].as_array().into_iter().flatten() {
            let (id, key, into) = (agent_of(p)?, p["key"].as_str()?, p["into"].as_f64()?);
            let key = key.to_string();
            places.insert(
                (id.host, id.pid),
                Kept {
                    key,
                    into: into as f32,
                },
            );
        }
        let shown = v["shown"].as_u64().unwrap_or(0) as usize;
        let mut session = Session {
            shown: shown.min(windows.len().saturating_sub(1)),
            windows,
            drafts,
            places,
        };
        session.merge_same();
        session.collapse();
        Some(session)
    }

    /// Windows bound to the very same agent (host and pid: a same-named agent on another machine
    /// once stood in for the shown one's, a second window each start) merge into one: the shown
    /// one, else the one with the most columns. The others' terminals stay in tmux.
    fn merge_same(&mut self) {
        let mut best: HashMap<AgentId, usize> = HashMap::new();
        for (at, w) in self.windows.iter().enumerate() {
            let Some(a) = w.agent.clone() else { continue };
            let kept = best.entry(a).or_insert(at);
            let more = w.cols.len() > self.windows[*kept].cols.len();
            if *kept != self.shown && (at == self.shown || more) {
                *kept = at;
            }
        }
        let keep: Vec<bool> = (self.windows.iter().enumerate())
            .map(|(at, w)| w.agent.as_ref().is_none_or(|a| best[a] == at))
            .collect();
        let shown = (self.windows.get(self.shown))
            .and_then(|w| w.agent.as_ref())
            .map_or(self.shown, |a| best[a]);
        self.retain(keep, shown);
    }

    /// Windows claiming the same agent (its host, folder and name; its pid when it has no name:
    /// one that came back under a new pid was given a second window) collapse into the one with
    /// the most columns. A window with columns besides its agent's always stays.
    fn collapse(&mut self) {
        let mut best: HashMap<String, usize> = HashMap::new();
        for (at, w) in self.windows.iter().enumerate() {
            if let Some(who) = who(w) {
                let kept = best.entry(who).or_insert(at);
                if w.cols.len() > self.windows[*kept].cols.len() {
                    *kept = at;
                }
            }
        }
        let keep: Vec<bool> = (self.windows.iter().enumerate())
            .map(|(at, w)| {
                let own = w.cols.iter().any(|c| c.kind != Kind::Agent);
                own || who(w).is_none_or(|k| best[&k] == at)
            })
            .collect();
        let shown = self.windows.get(self.shown).and_then(who);
        let shown = match keep.get(self.shown) {
            Some(false) => shown.map_or(0, |k| best[&k]),
            _ => self.shown,
        };
        self.retain(keep, shown);
    }

    /// Windows nobody made but the app (its agent's column only, no name or folder) whose agent
    /// is gone are dropped: the app gave the agent a window when it was listed, and gives a new
    /// one when it comes back. Only on a host that lists agents now (one not heard from yet, or
    /// out of reach, keeps its windows).
    pub fn drop_gone(&mut self, live: &[AgentId]) {
        let gone = |w: &Win| {
            let Some(a) = &w.agent else { return false };
            let bare = w.name.is_none() && w.dir.is_none() && w.root.is_none();
            let own = w.cols.iter().any(|c| c.kind != Kind::Agent);
            let listed = live.iter().any(|l| l.host == a.host);
            bare && !own && listed && !live.contains(a)
        };
        let keep: Vec<bool> = self.windows.iter().map(|w| !gone(w)).collect();
        let shown = self.shown;
        self.retain(keep, shown);
    }

    /// Keeps the flagged windows; the shown one is `shown` (or the next kept one) in the new list.
    fn retain(&mut self, keep: Vec<bool>, shown: usize) {
        let before = keep[..shown.min(keep.len())].iter().filter(|k| **k).count();
        let mut flags = keep.into_iter();
        self.windows.retain(|_| flags.next().unwrap_or(true));
        self.shown = before.min(self.windows.len().saturating_sub(1));
    }
}

/// The agent a window claims: host, folder and name as last seen, else host and pid.
fn who(w: &Win) -> Option<String> {
    let a = w.agent.as_ref()?;
    Some(match (&w.agent_name, &w.agent_cwd) {
        (Some(name), Some(cwd)) if !name.is_empty() => format!("{}\n{cwd}\n{name}", a.host),
        _ => format!("{}\n{}", a.host, a.pid),
    })
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
