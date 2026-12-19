//! The Keys page's rows: every named action with its chords and the user's nvim and tmux
//! bindings that clash with them (`keys::clash`), by section, and the filter over them (name,
//! chord, changed, clashing).

use crate::keys::bind::{self, Bound};
use crate::keys::clash::{External, clashes};
use crate::keys::table::{self, Binding};

pub struct KeyRow {
    pub binding: &'static Binding,
    pub chords: Vec<Bound>,
    /// Its chords are not the defaults.
    pub changed: bool,
    /// nvim's and tmux's bindings of those chords that mean something else.
    pub clashes: Vec<External>,
}

/// Which rows the page shows.
#[derive(Default)]
pub struct Filter {
    /// The field has the keys.
    pub typing: bool,
    /// Part of an action's title or name.
    pub query: String,
    /// Only the rows bound to this chord.
    pub found: Option<Bound>,
    pub changed: bool,
    pub clashes: bool,
}

impl Filter {
    fn shows(&self, r: &KeyRow) -> bool {
        let q = self.query.trim().to_lowercase();
        let title = crate::picker::actions::name(r.binding.action).to_lowercase();
        (q.is_empty() || title.contains(&q) || r.binding.name.contains(&q))
            && self.found.as_ref().is_none_or(|f| r.chords.contains(f))
            && (!self.changed || r.changed)
            && (!self.clashes || !r.clashes.is_empty())
    }
}

/// The rows `filter` shows, and how many of all are changed and clash.
pub fn rows(filter: &Filter, ext: &[External]) -> (Vec<KeyRow>, usize, usize) {
    let map = bind::current();
    let row = |b: &'static Binding| {
        let mine = map.chords.iter().filter(|(_, a)| *a == b.action);
        let chords: Vec<Bound> = mine.map(|(c, _)| c.clone()).collect();
        let theirs = ext
            .iter()
            .filter(|e| chords.contains(&e.chord) && clashes(b.name, e));
        let clashes = theirs.cloned().collect();
        let default = defaults(b);
        let changed = default.len() != chords.len() || default.iter().any(|c| !chords.contains(c));
        KeyRow {
            binding: b,
            chords,
            changed,
            clashes,
        }
    };
    let of = |s: &'static str| table::BINDINGS.iter().filter(move |b| b.section == s);
    let all = table::SECTIONS.into_iter().flat_map(of).map(row);
    let mut all: Vec<KeyRow> = all.collect();
    let changed = all.iter().filter(|r| r.changed).count();
    let clashing = all.iter().filter(|r| !r.clashes.is_empty()).count();
    all.retain(|r| filter.shows(r));
    (all, changed, clashing)
}

pub fn defaults(b: &Binding) -> Vec<Bound> {
    b.chords.iter().filter_map(|c| bind::parse(c)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_by_name_chord_and_state() {
        let names = |f: &Filter| -> Vec<_> {
            let (rows, ..) = rows(f, &[]);
            rows.iter().map(|r| r.binding.name).collect()
        };
        let all = Filter::default();
        assert_eq!(names(&all).len(), table::BINDINGS.len());
        let query = |q: &str| Filter {
            query: q.into(),
            ..Default::default()
        };
        assert_eq!(names(&query("PANE.close ")), ["pane.close"]);
        let found = Filter {
            found: bind::parse("alt+a"),
            ..Default::default()
        };
        assert_eq!(names(&found), ["pane.close"]);
        let clashes = Filter {
            clashes: true,
            ..Default::default()
        };
        assert!(names(&clashes).is_empty(), "no outside bindings given");
    }
}
