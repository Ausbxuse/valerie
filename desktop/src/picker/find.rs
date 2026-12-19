//! The `!` scope's full-text search: the server is asked for the words typed, one ask at a
//! time (a keystroke while one is out waits for its answer, then the latest words go), and the
//! sessions it finds join the rows the local match keeps.

use std::collections::HashSet;

use super::item::{Go, Item, Kind, scope};
use super::rank::Ranked;

/// The words to ask the server for in `query`: what follows `!`, when there are any.
pub fn words(query: &str) -> Option<String> {
    match scope(query) {
        (Some(Kind::Past), rest) if !rest.trim().is_empty() => Some(rest.trim().to_owned()),
        _ => None,
    }
}

/// A past session's row's (host, session).
pub fn key(it: &Item) -> Option<(&str, &str)> {
    match &it.go {
        Go::Resume(p) | Go::Read(p) => Some((p.host.as_str(), p.session.as_str())),
        _ => None,
    }
}

/// When to ask: at most one ask out; the newest words once it answers.
#[derive(Debug, Default)]
pub struct Asks {
    out: bool,
    want: String,
    asked: String,
}

impl Asks {
    /// The query now holds `words` (none: empty): the words to ask for now, if any.
    pub fn typed(&mut self, words: Option<String>) -> Option<String> {
        self.want = words.unwrap_or_default();
        self.next()
    }

    /// The ask out answered: the words to ask for next, if they moved on meanwhile.
    pub fn answered(&mut self) -> Option<String> {
        self.out = false;
        self.next()
    }

    fn next(&mut self) -> Option<String> {
        if self.out || self.want.is_empty() || self.want == self.asked {
            return None;
        }
        self.out = true;
        self.asked = self.want.clone();
        Some(self.asked.clone())
    }
}

/// The sessions the server found for some words.
#[derive(Debug, Default)]
pub struct Found {
    words: String,
    keys: HashSet<(String, String)>,
}

impl Found {
    pub fn new(words: String, rows: &[Item]) -> Found {
        let keys = rows.iter().filter_map(key);
        let keys = keys.map(|(h, s)| (h.to_owned(), s.to_owned())).collect();
        Found { words, keys }
    }

    /// A search answered: the past rows are its.
    pub fn any(&self) -> bool {
        !self.words.is_empty()
    }

    /// After the local match for `query`: the found sessions it missed, when found for its words.
    pub fn add(&self, query: &str, items: &[Item], ranked: &mut Ranked) {
        if words(query).as_deref() != Some(self.words.as_str()) {
            return;
        }
        let kept: HashSet<usize> = ranked.rows.iter().copied().collect();
        for (i, it) in items.iter().enumerate() {
            let hit = key(it).is_some_and(|(h, s)| self.keys.contains(&(h.into(), s.into())));
            if hit && !kept.contains(&i) {
                ranked.rows.push(i);
                ranked.matched += 1;
            }
        }
    }
}
