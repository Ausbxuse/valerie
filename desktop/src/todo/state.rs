//! What the todo column knows (no gpui): Home.md's lines, the row the keys act on, the line
//! being typed, the changes that undo the last ones, and the history being looked at. Keys go
//! in; the request to make comes out.

use valerie_proto::vault::{At, LineKind, Place, TodoLine, TodoOp, Version};

use super::keymap::{self, Act, HISTORY, LIST, Past, SEQS};
use crate::agents::composer::Composer;
use crate::keys::local::{find, starts};

/// A request for the view to make.
#[derive(Clone, Debug, PartialEq)]
pub enum Do {
    None,
    /// Send this change; `undoable`: keep what undoes it (an undo itself is not kept).
    Send {
        op: TodoOp,
        undoable: bool,
    },
    /// Fetch Home.md's kept versions.
    History,
    Restore(String),
}

/// A line being typed: the words of line `line`, or a new line after `after`.
#[derive(Debug, Default)]
pub struct Edit {
    pub line: Option<At>,
    pub after: Option<At>,
    /// A new thought (`- words`) rather than a task.
    pub note: bool,
    pub draft: Composer,
}

#[derive(Debug, Default)]
pub struct History {
    pub versions: Vec<Version>,
    pub sel: usize,
    pub loading: bool,
}

#[derive(Debug, Default)]
pub struct Todos {
    pub lines: Vec<TodoLine>,
    pub loaded: bool,
    /// The selected row, by where its line is and what it says.
    pub sel: Option<At>,
    pub edit: Option<Edit>,
    pub history: Option<History>,
    pub error: Option<String>,
    /// `d` or `g` typed, waiting for its second.
    pending: Option<char>,
    undo: Vec<TodoOp>,
}

/// A line the keys move over: a task or thought with words.
pub fn is_row(l: &TodoLine) -> bool {
    matches!(l.kind, LineKind::Todo | LineKind::Note) && !l.text.is_empty()
}

/// A line drawn: a row, or a heading with a title.
pub fn is_drawn(l: &TodoLine) -> bool {
    is_row(l) || l.kind == LineKind::Heading && !l.text.is_empty()
}

impl Todos {
    /// The lines' indexes the keys move over.
    pub fn rows(&self) -> Vec<usize> {
        (0..self.lines.len())
            .filter(|&i| is_row(&self.lines[i]))
            .collect()
    }

    /// The selected line's index now: the nearest line saying what it said.
    pub fn selected(&self) -> Option<usize> {
        let sel = self.sel.as_ref()?;
        let rows = self.rows();
        let same = rows.iter().filter(|&&i| self.lines[i].raw == sel.raw);
        same.min_by_key(|&&i| i.abs_diff(sel.line)).copied()
    }

    fn at(&self, i: usize) -> At {
        At {
            line: i,
            raw: self.lines[i].raw.clone(),
        }
    }

    fn select(&mut self, i: Option<usize>) {
        if let Some(i) = i {
            self.sel = Some(self.at(i));
        }
    }

    /// Home.md's lines now; the selection stays on its line, else on the row in its place.
    pub fn apply(&mut self, lines: Vec<TodoLine>) {
        let near = self.sel.as_ref().map_or(0, |s| s.line);
        self.lines = lines;
        self.loaded = true;
        self.error = None;
        if self.selected().is_none() {
            let rows = self.rows();
            let i = rows.iter().find(|&&i| i >= near).or(rows.last()).copied();
            self.sel = None;
            self.select(i);
        } else {
            let i = self.selected();
            self.select(i);
        }
    }

    /// The server's answer to a change: what undoes it.
    pub fn sent(&mut self, undo: TodoOp, undoable: bool) {
        // A line added: select it (its line may come a moment later).
        if let TodoOp::Remove { at } = &undo {
            self.sel = Some(at.clone());
        }
        if undoable {
            self.undo.push(undo);
        }
    }

    /// A key while no line is typed: the key's name (`j`, `enter`), shift held.
    pub fn key(&mut self, key: &str, shift: bool) -> Do {
        if self.history.is_some() {
            return self.history_key(key);
        }
        let was = self.pending.take();
        let Some(key) = keymap::spelled(key, shift) else {
            return Do::None;
        };
        let seq = was.and_then(|p| find(SEQS, &format!("{p}{key}")));
        if seq.is_none() && starts(SEQS, &key) {
            self.pending = key.chars().next();
            return Do::None;
        }
        match seq.or_else(|| find(LIST, &key)) {
            Some(act) => self.act(act),
            None => Do::None,
        }
    }

    /// What `act` does to the list and the selected row.
    fn act(&mut self, act: Act) -> Do {
        let rows = self.rows();
        let pos = self
            .selected()
            .and_then(|s| rows.iter().position(|&i| i == s));
        let sel = pos.map(|p| rows[p]);
        let step = |by: isize| {
            let p = pos.map_or(0, |p| p.saturating_add_signed(by));
            rows.get(p.min(rows.len().saturating_sub(1))).copied()
        };
        match act {
            Act::Next => self.select(step(1)),
            Act::Prev => self.select(step(-1)),
            Act::Last => self.select(rows.last().copied()),
            Act::First => self.select(rows.first().copied()),
            Act::Remove => return self.remove(sel),
            Act::Toggle => return self.toggle(sel),
            Act::Below => self.start(None, sel),
            Act::Edit if sel.is_some() => self.start(sel, sel),
            Act::Edit => {}
            Act::Undo => {
                if let Some(op) = self.undo.pop() {
                    return Do::Send {
                        op,
                        undoable: false,
                    };
                }
            }
            Act::History => {
                self.history = Some(History {
                    loading: true,
                    ..History::default()
                });
                return Do::History;
            }
        }
        Do::None
    }

    fn toggle(&mut self, sel: Option<usize>) -> Do {
        let Some(i) = sel else { return Do::None };
        let Some(done) = self.lines[i].done else {
            return Do::None;
        };
        let op = TodoOp::Toggle {
            at: self.at(i),
            done: !done,
        };
        Do::Send { op, undoable: true }
    }

    fn remove(&mut self, sel: Option<usize>) -> Do {
        let Some(i) = sel else { return Do::None };
        let op = TodoOp::Remove { at: self.at(i) };
        Do::Send { op, undoable: true }
    }

    /// Starts typing line `line`'s words, or (none) a new line after `after`.
    fn start(&mut self, line: Option<usize>, after: Option<usize>) {
        let mut draft = Composer::default();
        if let Some(i) = line {
            draft.restore(self.lines[i].text.clone());
        }
        let note = line.is_none() && after.is_some_and(|i| self.lines[i].kind == LineKind::Note);
        self.edit = Some(Edit {
            line: line.map(|i| self.at(i)),
            after: after.filter(|_| line.is_none()).map(|i| self.at(i)),
            note,
            draft,
        });
    }

    /// Ends the typing: the change it makes, if any.
    pub fn save(&mut self) -> Do {
        let Some(e) = self.edit.take() else {
            return Do::None;
        };
        let words = e
            .draft
            .text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if words.is_empty() {
            return Do::None;
        }
        let op = match e.line {
            Some(at) if self.lines.get(at.line).is_some_and(|l| l.text == words) => {
                return Do::None;
            }
            Some(at) => TodoOp::Reword { at, words },
            None => {
                let raw = if e.note {
                    format!("- {words}")
                } else {
                    format!("- [ ] {words}")
                };
                let place = e.after.map_or(Place::End, Place::After);
                TodoOp::Add { place, raw }
            }
        };
        Do::Send { op, undoable: true }
    }

    pub fn cancel(&mut self) {
        self.edit = None;
    }

    pub fn versions(&mut self, versions: Vec<Version>) {
        if let Some(h) = self.history.as_mut() {
            h.versions = versions;
            h.loading = false;
        }
    }

    fn history_key(&mut self, key: &str) -> Do {
        let Some(h) = self.history.as_mut() else {
            return Do::None;
        };
        match find(HISTORY, key) {
            Some(Past::Older) => h.sel = (h.sel + 1).min(h.versions.len().saturating_sub(1)),
            Some(Past::Newer) => h.sel = h.sel.saturating_sub(1),
            Some(Past::Restore) => {
                let name = h.versions.get(h.sel).map(|v| v.name.clone());
                self.history = None;
                if let Some(name) = name {
                    self.undo.clear();
                    return Do::Restore(name);
                }
            }
            Some(Past::Leave) => self.history = None,
            None => {}
        }
        Do::None
    }
}
