//! The files column's state machine (no I/O): the folder shown, its listings, the selection
//! (kept per folder), the `/` filter and hidden files, and what each key does (yazi's keys).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::listing::{Entry, Listing};
use super::order::{Opts, arrange};
use crate::keys::local::{Group, Key, find, group, k, starts};

/// What a key does (yazi's keys).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Top,
    Bottom,
    Down,
    Up,
    Parent,
    Enter,
    Hidden,
    Filter,
    Escape,
    Close,
}

/// The column's keys: typed text (`G` is shift+g) or a key's name (`down`, `escape`).
const KEYS: &[Key<Act>] = &[
    k(&["j", "down"], Act::Down, "Next"),
    k(&["k", "up"], Act::Up, "Previous"),
    k(&["G"], Act::Bottom, "Last"),
    k(&["l", "right", "enter"], Act::Enter, "Open"),
    k(&["h", "left", "-"], Act::Parent, "Up a folder"),
    k(&["/", "f"], Act::Filter, "Filter"),
    k(&["."], Act::Hidden, "Hidden files"),
    k(&["escape"], Act::Escape, "Clear the filter, else close"),
    k(&["q"], Act::Close, "Close"),
];

/// `gg`, apart from `KEYS` so a named key (`up`) never reads as a sequence.
const SEQS: &[Key<Act>] = &[k(&["gg"], Act::Top, "First")];

/// The files column's keys, as the keys panel lists them.
pub fn groups() -> Vec<Group> {
    let mut keys = group("Files", KEYS);
    keys.1.extend(group("", SEQS).1);
    vec![keys]
}

/// What the view does after a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Out {
    /// Nothing to do but draw.
    Draw,
    /// The key isn't the column's.
    Ignored,
    /// These folders need listing (the shown one, its parent, the selected folder).
    Load(Vec<PathBuf>),
    /// Open this file (editor or viewer).
    Open(PathBuf),
    /// `q`: close the column.
    Close,
}

pub struct Nav {
    pub cwd: PathBuf,
    pub opts: Opts,
    pub dirs: HashMap<PathBuf, Listing>,
    /// The shown folder's rows: indices into its listing.
    pub rows: Vec<usize>,
    pub sel: usize,
    /// The name selected in each folder visited.
    picked: HashMap<PathBuf, String>,
    pub filter: String,
    /// Typing the filter.
    pub typing: bool,
    /// `g` waits for its second key.
    g: bool,
}

impl Nav {
    pub fn new(cwd: PathBuf, opts: Opts) -> Nav {
        Nav {
            cwd,
            opts,
            dirs: HashMap::new(),
            rows: Vec::new(),
            sel: 0,
            picked: HashMap::new(),
            filter: String::new(),
            typing: false,
            g: false,
        }
    }

    /// The selected entry and its path.
    pub fn selected(&self) -> Option<(&Entry, PathBuf)> {
        let l = self.dirs.get(&self.cwd)?;
        let e = &l.entries[*self.rows.get(self.sel)?];
        Some((e, self.cwd.join(&e.name)))
    }

    /// A folder's rows as shown (hidden files per the toggle; the filter only in the shown one).
    pub fn rows_of(&self, dir: &Path) -> Option<(&Listing, Vec<usize>)> {
        let l = self.dirs.get(dir)?;
        let filter = if dir == self.cwd {
            self.filter.as_str()
        } else {
            ""
        };
        Some((l, arrange(&l.entries, &self.opts, filter)))
    }

    /// The folders to list for what is on screen and not listed yet.
    pub fn wanted(&self) -> Vec<PathBuf> {
        let mut v = vec![self.cwd.clone()];
        v.extend(self.cwd.parent().map(Path::to_path_buf));
        v.extend(self.selected().filter(|(e, _)| e.is_dir).map(|(_, p)| p));
        v.retain(|d| !self.dirs.contains_key(d));
        v
    }

    /// A listing came: rows rebuilt, the selection kept on the same name.
    pub fn loaded(&mut self, dir: PathBuf, listing: Listing) -> Out {
        let shown = dir == self.cwd;
        self.dirs.insert(dir, listing);
        if shown {
            self.rearrange();
        }
        self.load()
    }

    fn load(&self) -> Out {
        match self.wanted() {
            w if w.is_empty() => Out::Draw,
            w => Out::Load(w),
        }
    }

    /// Rows rebuilt after a listing, the filter or the hidden toggle changed.
    fn rearrange(&mut self) {
        let name = self.selected().map(|(e, _)| e.name.clone());
        let name = name.or_else(|| self.picked.get(&self.cwd).cloned());
        self.rows = self.rows_of(&self.cwd).map(|(_, r)| r).unwrap_or_default();
        let l = self.dirs.get(&self.cwd);
        let at = name.and_then(|n| {
            let l = l?;
            self.rows.iter().position(|&i| l.entries[i].name == n)
        });
        self.sel = at
            .unwrap_or(self.sel)
            .min(self.rows.len().saturating_sub(1));
    }

    fn remember(&mut self) {
        if let Some((e, _)) = self.selected() {
            let name = e.name.clone();
            self.picked.insert(self.cwd.clone(), name);
        }
    }

    /// Shows `dir`, selecting `pick` in it (the folder just left, going up).
    pub fn go(&mut self, dir: PathBuf, pick: Option<String>) -> Out {
        self.remember();
        if let Some(p) = pick {
            self.picked.insert(dir.clone(), p);
        }
        self.cwd = dir;
        self.filter.clear();
        self.typing = false;
        self.sel = 0;
        self.rows.clear();
        self.rearrange();
        self.load()
    }

    pub fn move_by(&mut self, d: isize) -> Out {
        let last = self.rows.len().saturating_sub(1) as isize;
        self.sel = (self.sel as isize + d).clamp(0, last.max(0)) as usize;
        self.remember();
        self.load()
    }

    fn parent(&mut self) -> Out {
        let Some(up) = self.cwd.parent().map(Path::to_path_buf) else {
            return Out::Draw;
        };
        let me = self
            .cwd
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        self.go(up, me)
    }

    /// `l` / Enter: into the selected folder, or open the selected file.
    fn enter(&mut self) -> Out {
        match self.selected() {
            Some((e, _)) if e.broken => Out::Draw,
            Some((e, path)) if e.is_dir => self.go(path, None),
            Some((_, path)) => Out::Open(path),
            None => Out::Draw,
        }
    }

    pub fn toggle_hidden(&mut self) -> Out {
        self.opts.show_hidden = !self.opts.show_hidden;
        self.rearrange();
        Out::Draw
    }

    /// A key (gpui's name: "j", "enter", "escape", "backspace"; `ch` its typed text).
    pub fn key(&mut self, key: &str, ch: Option<&str>) -> Out {
        if self.typing {
            return self.filter_key(key, ch);
        }
        let g = std::mem::take(&mut self.g);
        let ch = ch.unwrap_or("");
        let seq = find(SEQS, &format!("g{ch}")).filter(|_| g);
        if seq.is_none() && starts(SEQS, ch) {
            self.g = true;
            return Out::Draw;
        }
        // Typed text first; a key's name only for keys that type nothing of their own.
        let named = || find(KEYS, key).filter(|_| key.len() > 1);
        match seq.or_else(|| find(KEYS, ch)).or_else(named) {
            Some(act) => self.act(act),
            None => Out::Ignored,
        }
    }

    fn act(&mut self, act: Act) -> Out {
        match act {
            Act::Top => self.move_by(-(self.sel as isize)),
            Act::Bottom => self.move_by(self.rows.len() as isize),
            Act::Down => self.move_by(1),
            Act::Up => self.move_by(-1),
            Act::Parent => self.parent(),
            Act::Enter => self.enter(),
            Act::Hidden => self.toggle_hidden(),
            Act::Filter => {
                self.typing = true;
                Out::Draw
            }
            Act::Escape if !self.filter.is_empty() => self.set_filter(String::new()),
            Act::Escape | Act::Close => Out::Close,
        }
    }

    fn filter_key(&mut self, key: &str, ch: Option<&str>) -> Out {
        match key {
            "enter" => {
                self.typing = false;
                Out::Draw
            }
            "escape" => {
                self.typing = false;
                self.set_filter(String::new())
            }
            "backspace" => {
                let mut f = self.filter.clone();
                f.pop();
                self.set_filter(f)
            }
            _ => match ch.filter(|c| !c.chars().any(char::is_control)) {
                Some(c) => self.set_filter(format!("{}{c}", self.filter)),
                None => Out::Draw,
            },
        }
    }

    fn set_filter(&mut self, f: String) -> Out {
        self.filter = f;
        self.rearrange();
        self.load()
    }
}

#[cfg(test)]
#[path = "nav_tests.rs"]
mod tests;
