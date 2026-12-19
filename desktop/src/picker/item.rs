//! A picker row as the shell hands it over: its kind, its words (label, detail, trail), where
//! Enter goes; and the scope a query's first character narrows the list to.

use std::path::{Path, PathBuf};

use valerie_proto::{Agent, AgentId, Status};

use crate::shell::column::Header;
use crate::shell::keymap::Action;
use crate::shell::strip::ColId;

pub use super::kind::{Kind, LEGEND};

/// Where Enter goes.
#[derive(Clone, Debug, PartialEq)]
pub enum Go {
    Run(Action),
    Agent(AgentId),
    /// A window (its place among them all).
    Window(usize),
    Column(ColId),
    File(PathBuf),
    /// A file at a line (a grep hit).
    Line(PathBuf, u32),
    /// A past session to resume.
    Resume(Box<valerie_proto::past::Past>),
    /// A past message (archive search's hit): its session read-only, at the message.
    Read(Box<valerie_proto::past::Past>),
    /// A new window whose shells run on this machine (iter-864's hosts picker).
    Host(String),
    /// The shown window's new name (its rename field).
    Rename(String),
    /// The shown window's new folder (its change-directory field).
    Dir(String),
    /// A viewer column's PDF outline entry (0-based).
    Outline(ColId, usize),
    /// A browser column's tab (0-based): the column focused on that tab.
    Tab(ColId, usize),
    /// A commit (its short hash): its patch, opened.
    Commit(String),
    /// A branch to check out (the picker asks first).
    Branch(String),
    /// A stash (`stash@{n}`): its patch, opened.
    Stash(String),
    /// A line (1-based) and column (1-based, 0: its first non-blank) of the editor's buffer.
    BufLine(u32, u32),
    /// The editor's `:help` at this tag.
    Help(String),
    /// A picture, video or paper embedded in the editor's note.
    Media(PathBuf),
    /// A keymap typed into the editor (`nvim_input` notation).
    Keys(String),
    /// An emoji, typed where the keyboard was.
    Emoji(String),
}

/// An agent row's state or a diagnostic's severity, tinting its icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Plain,
    Work,
    Asks,
    /// A diagnostic's severity.
    Error,
    Warn,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub kind: Kind,
    /// Bright, in the name column.
    pub label: String,
    /// Dim, after the name column.
    pub detail: String,
    /// Quiet at the row's end: an action's chords, else the kind's prefix.
    pub trail: String,
    pub tone: Tone,
    pub go: Go,
}

impl Item {
    pub fn new(kind: Kind, label: String, detail: String, go: Go) -> Item {
        Item {
            kind,
            label,
            detail,
            trail: kind.prefix().to_string(),
            tone: Tone::Plain,
            go,
        }
    }

    /// What the query matches: the label, then the detail two spaces on (a file: its path only,
    /// so `.rs$` ends it).
    pub fn hay(&self) -> String {
        if self.detail.is_empty() || self.kind == Kind::File {
            return self.label.clone();
        }
        format!("{}  {}", self.label, self.detail)
    }

    pub fn agent(a: &Agent) -> Item {
        let (word, tone) = match a.status {
            Status::Idle => ("idle", Tone::Plain),
            Status::Busy => ("working", Tone::Work),
            Status::Waiting => ("asks", Tone::Asks),
        };
        let detail = format!("{} · {word}", tilde(&a.cwd));
        let mut it = Item::new(Kind::Agent, a.name.clone(), detail, Go::Agent(a.id()));
        it.tone = tone;
        it
    }

    /// A column of the strip, named by its place's last part (else its mode word; the agent
    /// column with no agent open has neither); the mode word leads the detail, so `#term` and
    /// `#todo` find their columns.
    pub fn column(id: ColId, header: &Header, focused: bool) -> Item {
        let place = tilde(header.place.trim_end_matches('/'));
        let name = place
            .rsplit('/')
            .next()
            .filter(|n| !n.is_empty() && *n != "~");
        let word = Some(header.mode.to_lowercase()).filter(|m| !m.is_empty());
        let label = name.map_or_else(
            || word.clone().unwrap_or_else(|| "agent".into()),
            str::to_string,
        );
        let mut detail = match word.filter(|w| *w != label) {
            Some(w) => format!("{w} · {}", tilde(&header.place)),
            None => tilde(&header.place),
        };
        if focused {
            detail.push_str(" · open now");
        }
        Item::new(Kind::Column, label, detail, Go::Column(id))
    }

    /// A file under `root`: its path from the root, then the root's name.
    pub fn file(root: &Path, path: PathBuf) -> Item {
        let rel = path.strip_prefix(root).unwrap_or(&path);
        let label = rel.to_string_lossy().into_owned();
        let detail = root.file_name().map(|n| n.to_string_lossy().into_owned());
        Item::new(
            Kind::File,
            label,
            detail.unwrap_or_default(),
            Go::File(path),
        )
    }

    /// One of the editor's buffers: its name, its folder from `~`, `+` when changed.
    /// A browser tab of the window, as iter-864's: its title, then its site.
    pub fn tab(col: ColId, n: usize, (title, url): (String, String)) -> Item {
        let shown = crate::browser::head::shown_url(&url);
        let web = url.starts_with("http");
        let site = if web {
            shown.split('/').next().unwrap_or_default()
        } else {
            &shown
        };
        let site = site.to_string();
        let label = if title.is_empty() { url } else { title };
        Item::new(Kind::Tab, label, site, Go::Tab(col, n))
    }

    pub fn buffer(path: &str, modified: bool) -> Item {
        let p = Path::new(path);
        let name = p
            .file_name()
            .map_or(path.into(), |n| n.to_string_lossy().into_owned());
        let dir = p
            .parent()
            .map(|d| tilde(&d.to_string_lossy()))
            .unwrap_or_default();
        let mut it = Item::new(Kind::Buffer, name, dir, Go::File(p.into()));
        if modified {
            it.trail = "+".into();
        }
        it
    }

    /// A file picked lately: its whole path from `~`.
    pub fn recent(path: PathBuf) -> Item {
        let label = tilde(&path.to_string_lossy());
        Item::new(Kind::File, label, String::new(), Go::File(path))
    }
}

/// `path` with the home directory written `~`.
pub fn tilde(path: &str) -> String {
    let home = std::env::var("HOME").unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && (rest.is_empty() || rest.starts_with('/')) => {
            format!("~{rest}")
        }
        _ => path.to_string(),
    }
}

/// The kind a query's first character narrows to, and the query left to match.
pub fn scope(query: &str) -> (Option<Kind>, &str) {
    let first = query.chars().next().and_then(Kind::of_prefix);
    match first {
        Some(k) => (Some(k), query[1..].trim_start()),
        None => (None, query),
    }
}

#[cfg(test)]
#[path = "item_tests.rs"]
mod tests;
