//! What the picker sheet knows: its rows, the query and its caret, the ranking, the selected row
//! and the rows scrolled past. Keys in (iter-864's fzf keys), what to do out; no gpui.

use super::find::{Found, key};
use super::item::{Item, Kind};
use super::rank::{Query, Ranked};

#[derive(Default)]
pub struct Picker {
    pub items: Vec<Item>,
    pub marks: std::collections::BTreeMap<super::marks::Place, Item>,
    pub query: String,
    /// The caret, a byte offset into the query.
    pub caret: usize,
    /// The whole query is selected (a rename field opens so): typing replaces it.
    pub all: bool,
    pub ranked: Ranked,
    pub sel: usize,
    /// The first ranked row on screen.
    pub top: usize,
    /// Rows the sheet shows at once.
    pub rows: usize,
    /// The past sessions the server found by their text.
    pub found: Found,
}

/// What a key asks of the sheet.
#[derive(Debug, PartialEq)]
pub enum Out {
    Stay,
    Pick(Item),
    Quickfix(Vec<Item>),
    Close,
}

/// A key as the platform reports it: its name, the text it types, and the held modifiers.
#[derive(Clone, Copy, Debug)]
pub struct Key<'a> {
    pub key: &'a str,
    pub text: Option<&'a str>,
    pub ctrl: bool,
    pub alt: bool,
}

impl Picker {
    pub fn new(items: Vec<Item>, query: &str) -> Picker {
        let mut p = Picker {
            items,
            query: query.to_owned(),
            caret: query.len(),
            rows: 1,
            ..Picker::default()
        };
        p.ranked = p.rank();
        p
    }

    /// The kind the query narrows to.
    pub fn scope(&self) -> Option<Kind> {
        super::item::scope(&self.query).0
    }

    pub fn selected(&self) -> Option<&Item> {
        self.ranked.rows.get(self.sel).map(|&i| &self.items[i])
    }

    /// More rows (the walk's files): the ranking grows, the selection stays on its row.
    pub fn extend(&mut self, more: Vec<Item>) {
        let was = self.ranked.rows.get(self.sel).copied();
        let start = self.items.len();
        self.items.extend(more);
        if self.scope() == Some(Kind::Past) && self.found.any() {
            // Archive search can replace existing rows and add hits outside the fuzzy match.
            self.ranked = self.rank();
        } else if self.items.len() > start {
            Query::new(&self.query).append(&mut self.ranked, &self.items, start, super::rank::MAX);
        }
        let at = was.and_then(|w| self.ranked.rows.iter().position(|&i| i == w));
        self.sel = at.unwrap_or(0);
        self.show_sel();
    }

    /// Remove marks that point at files no longer present on this host.
    pub(super) fn refresh_files(&mut self, rows: Vec<Item>) {
        if !self.marks.is_empty() {
            let paths: std::collections::HashSet<_> = rows
                .iter()
                .filter_map(|it| match &it.go {
                    super::item::Go::File(path) => Some(path),
                    _ => None,
                })
                .collect();
            self.marks.retain(|_, it| match &it.go {
                super::item::Go::File(path) => paths.contains(path),
                _ => true,
            });
        }
        self.replace(Kind::File, rows);
    }

    /// `rows` in place of `kind`'s, where those were: the selection stays on its row.
    pub fn replace(&mut self, kind: Kind, rows: Vec<Item>) {
        if self.items.iter().filter(|it| it.kind == kind).eq(&rows) {
            return;
        }
        let was = self.selected().map(|it| (it.kind, it.label.clone()));
        let first = self.items.iter().position(|it| it.kind == kind);
        let at = first.unwrap_or(self.items.len());
        self.items.retain(|it| it.kind != kind);
        self.items.splice(at..at, rows);
        self.ranked = self.rank();
        let same = |&i: &usize| {
            let it = &self.items[i];
            was.as_ref()
                .is_some_and(|(k, l)| it.kind == *k && it.label == *l)
        };
        self.sel = self.ranked.rows.iter().position(same).unwrap_or(0);
        self.show_sel();
    }

    /// The rows of `kind` go (a new grep's query): the ranking shrinks, the selection to the top.
    pub fn drop_kind(&mut self, kind: Kind) {
        self.items.retain(|it| it.kind != kind);
        self.ranked = self.rank();
        (self.sel, self.top) = (0, 0);
    }

    /// The past sessions the server found holding `words`: they join the match, new ones as rows.
    pub fn found(&mut self, words: String, rows: Vec<Item>) {
        self.found = Found::new(words, &rows);
        let mut fresh = Vec::new();
        for r in rows {
            let k = key(&r);
            let had = self
                .items
                .iter_mut()
                .find(|it| it.kind == r.kind && key(it) == k);
            match had {
                // archive search: a listed session's row now says the matching line
                Some(it) => *it = r,
                None => fresh.push(r),
            }
        }
        self.extend(fresh);
    }

    fn rank(&self) -> Ranked {
        let mut ranked = super::rank::search(&self.query, &self.items);
        self.found.add(&self.query, &self.items, &mut ranked);
        ranked
    }

    /// The sheet holds `rows` rows now.
    pub fn set_rows(&mut self, rows: usize) {
        self.rows = rows.max(1);
        self.show_sel();
    }

    pub fn set_query(&mut self, query: String, caret: usize) {
        self.caret = caret.min(query.len());
        if query != self.query {
            let refined = self.ranked.refine(&self.items, &self.query, &query);
            self.query = query;
            self.ranked = refined.unwrap_or_else(|| self.rank());
            (self.sel, self.top) = (0, 0);
        }
    }

    pub(super) fn move_sel(&mut self, by: isize) {
        let n = self.ranked.rows.len() as isize;
        if n > 0 {
            self.sel = (self.sel as isize + by).clamp(0, n - 1) as usize;
            self.show_sel();
        }
    }

    fn show_sel(&mut self) {
        if self.sel < self.top {
            self.top = self.sel;
        } else if self.sel >= self.top + self.rows {
            self.top = self.sel + 1 - self.rows;
        }
    }

    /// A click on the `n`th ranked row: selects it.
    pub fn click(&mut self, n: usize) {
        self.sel = n.min(self.ranked.rows.len().saturating_sub(1));
    }

    pub fn key(&mut self, k: Key) -> Out {
        let page = (self.rows / 2).max(1) as isize;
        match (k.ctrl, k.alt, k.key) {
            (false, false, "escape") | (true, _, "c" | "g" | "[") | (false, true, "a") => {
                return Out::Close;
            }
            (false, false, "enter") => return self.accept(false),
            (true, _, "q") => return self.accept(true),
            (false, false, "tab") => self.mark(1),
            (false, false, "backtab") => self.mark(-1),
            (true, true, "a") => self.toggle_all(),
            (false, false, "down") | (true, _, "n" | "j") => self.move_sel(1),
            (false, false, "up") | (true, _, "p" | "k") => self.move_sel(-1),
            (false, false, "pagedown") | (true, _, "f") => self.move_sel(page),
            (false, false, "pageup") | (true, _, "b") => self.move_sel(-page),
            _ => self.edit(k),
        }
        Out::Stay
    }

    fn edit(&mut self, k: Key) {
        let (mut q, mut at) = (self.query.clone(), self.caret.min(self.query.len()));
        // A selected query goes with the first key that types or deletes; a move keeps it.
        let moves =
            ["left", "right", "home", "end"].contains(&k.key) || (k.ctrl && "ae".contains(k.key));
        if std::mem::take(&mut self.all) && !moves {
            (q, at) = (String::new(), 0);
        }
        let prev = q[..at].char_indices().next_back().map_or(0, |(i, _)| i);
        let next = q[at..].chars().next().map_or(at, |c| at + c.len_utf8());
        let word = q[..at].trim_end().rfind(' ').map_or(0, |i| i + 1);
        let cut = |a: usize, b: usize| format!("{}{}", &q[..a], &q[b..]);
        let (query, caret) = match (k.ctrl, k.alt, k.key) {
            (false, false, "backspace") | (true, _, "h") => (cut(prev, at), prev),
            (false, false, "delete") => (cut(at, next), at),
            (true, _, "w") | (false, true, "backspace") => (cut(word, at), word),
            (true, _, "u") => (q[at..].to_string(), 0),
            (false, false, "left") => (q, prev),
            (false, false, "right") => (q, next),
            (true, _, "a") | (false, false, "home") => (q, 0),
            (true, _, "e") | (false, false, "end") => (q.clone(), q.len()),
            (false, false, _) => match k.text.filter(|t| !t.chars().any(char::is_control)) {
                Some(t) if !t.is_empty() => (format!("{}{t}{}", &q[..at], &q[at..]), at + t.len()),
                _ => return,
            },
            _ => return,
        };
        self.set_query(query, caret);
    }
}
