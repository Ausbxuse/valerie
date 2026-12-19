//! The keys panel's rows (no gpui): "This view" from the focused view's key tables,
//! "Everywhere" from this run's keymap (each row runs its action), "Terminal" from the prefix's
//! table, and a search over all three.

use super::views::View;
use super::{bind, table};
use crate::picker::actions;
use crate::shell::keymap::Action;
use crate::term::prefix_keys;

/// One row: what it does, its keycaps (space-separated), the window action Enter runs.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub what: String,
    pub keys: String,
    pub action: Option<Action>,
}

/// The panel's tabs, in their order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tab {
    View,
    Everywhere,
    Terminal,
}

pub const TABS: [Tab; 3] = [Tab::View, Tab::Everywhere, Tab::Terminal];

impl Tab {
    pub fn name(self) -> &'static str {
        match self {
            Tab::View => "This view",
            Tab::Everywhere => "Everywhere",
            Tab::Terminal => "Terminal",
        }
    }

    /// Tab (1) or Shift-Tab (-1), wrapping.
    pub fn step(self, by: isize) -> Tab {
        let at = TABS.iter().position(|t| *t == self).unwrap_or(0);
        TABS[(at as isize + by).rem_euclid(TABS.len() as isize) as usize]
    }
}

/// A titled run of rows.
pub type Section = (String, Vec<Row>);

/// The "Everywhere" sections from `map`: bound actions only, in the table's order.
pub fn everywhere(map: &bind::Keymap) -> Vec<Section> {
    let rows = |section| {
        let mine = table::BINDINGS.iter().filter(|b| b.section == section);
        let row = |b: &table::Binding| Row {
            what: actions::name(b.action),
            keys: map.labels(b.action).join(" "),
            action: Some(b.action),
        };
        mine.map(row).filter(|r| !r.keys.is_empty()).collect()
    };
    let all = table::SECTIONS.iter();
    all.map(|s| (s.to_string(), rows(*s))).collect()
}

/// The focused view's own keys, from the tables its handlers dispatch from.
pub fn of_view(view: View) -> Vec<Section> {
    let row = |(keys, what): (String, &str)| Row {
        what: what.to_string(),
        keys,
        action: None,
    };
    let groups = view.groups().into_iter();
    groups
        .map(|(t, r)| (t.to_string(), r.into_iter().map(row).collect()))
        .collect()
}

/// The keys after the terminals' prefix, which works from every column.
pub fn terminal() -> Vec<Section> {
    let config = crate::term::prefix::config();
    let (title, rows) = prefix_keys::group(config);
    let row = |(keys, what): (String, &str)| Row {
        what: what.to_string(),
        keys,
        action: None,
    };
    let title = format!("{title} (any column)");
    vec![(title, rows.into_iter().map(row).collect())]
}

/// The sections of `tab` (no focused view: it has no keys of its own).
pub fn of_tab(tab: Tab, view: Option<View>, every: &[Section]) -> Vec<Section> {
    match tab {
        Tab::View => view.map(of_view).unwrap_or_default(),
        Tab::Everywhere => every.to_vec(),
        Tab::Terminal => terminal(),
    }
}

/// Every row of `view`, `every` and the prefix matching `query` (in what it does or its keys), under
/// headings that say where each came from.
pub fn search(view: Option<View>, every: &[Section], query: &str) -> Vec<Section> {
    let q = query.trim().to_lowercase();
    let hit = |r: &Row| r.what.to_lowercase().contains(&q) || r.keys.to_lowercase().contains(&q);
    let mine = view.map(|v| (v.name(), of_view(v))).into_iter();
    let mine = mine.flat_map(|(name, s)| s.into_iter().map(move |(t, r)| (cap(name, &t), r)));
    let all = every
        .iter()
        .map(|(t, r)| (format!("Everywhere · {t}"), r.clone()));
    let prefix = terminal().into_iter().map(|(_, r)| ("Terminal".into(), r));
    let found = mine
        .chain(all)
        .chain(prefix)
        .map(|(t, r)| (t, r.into_iter().filter(hit).collect()));
    found.filter(|(_, r): &Section| !r.is_empty()).collect()
}

/// Where `query` is in `text`, for its marks (none when case folding moves bytes).
pub fn hits(text: &str, query: &str) -> Vec<std::ops::Range<usize>> {
    let (low, q) = (text.to_lowercase(), query.to_lowercase());
    if q.is_empty() || low.len() != text.len() {
        return Vec::new();
    }
    low.match_indices(&q).map(|(i, m)| i..i + m.len()).collect()
}

fn cap(view: &str, title: &str) -> String {
    let mut c = view.chars();
    let first = c.next().map(|f| f.to_uppercase().collect::<String>());
    format!("{}{} · {title}", first.unwrap_or_default(), c.as_str())
}

/// The `n`th row across `sections`.
pub fn nth(sections: &[Section], n: usize) -> Option<&Row> {
    sections.iter().flat_map(|(_, r)| r).nth(n)
}

/// How many rows `sections` hold.
pub fn count(sections: &[Section]) -> usize {
    sections.iter().map(|(_, r)| r.len()).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everywhere_follows_the_keymap() {
        let map =
            bind::Keymap::new("[keys]\n\"alt+d\" = \"none\"\n\"ctrl+t\" = \"terminal.new\"\n");
        let all = everywhere(&map);
        let names: Vec<&str> = all.iter().map(|s| s.0.as_str()).collect();
        assert_eq!(names, table::SECTIONS);
        let columns = &all[0].1;
        assert!(!columns.iter().any(|r| r.what == "Agent ↔ last column"));
        assert!(!columns.iter().any(|r| r.what == "Files"));
        let term = columns.iter().find(|r| r.what == "New terminal").unwrap();
        assert_eq!(term.keys, "Alt-Space Alt-Shift-Space Ctrl-t");
        assert_eq!(term.action, Some(Action::NewTerminal));
    }

    #[test]
    fn three_tabs_wrap_and_list_their_keys() {
        let names: Vec<_> = TABS.iter().map(|t| t.name()).collect();
        assert_eq!(names, ["This view", "Everywhere", "Terminal"]);
        assert_eq!(Tab::View.step(-1), Tab::Terminal);
        assert_eq!(Tab::Terminal.step(1), Tab::View);
        let every = everywhere(&bind::Keymap::new(""));
        for tab in TABS {
            assert!(
                count(&of_tab(tab, Some(View::Agent), &every)) > 3,
                "{tab:?}"
            );
        }
        assert!(of_tab(Tab::View, None, &every).is_empty());
        let prefix = of_tab(Tab::Terminal, None, &every);
        assert!(prefix[0].0.starts_with("After the prefix, "));
        assert_eq!(hits("Copy, copy", "COPY"), [0..4, 6..10]);
        assert!(prefix[0].1.iter().any(|r| r.what == "Copy mode"));
    }

    #[test]
    fn search_spans_the_view_and_everywhere() {
        let every = everywhere(&bind::Keymap::new(""));
        let found = search(Some(View::Terminal), &every, "copy");
        assert!(found[0].0.starts_with("Terminal · "), "{found:?}");
        let found = search(Some(View::Terminal), &every, "new term");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].0, "Everywhere · Columns");
        assert_eq!(
            nth(&found, 0).and_then(|r| r.action),
            Some(Action::NewTerminal)
        );
        assert!(search(None, &every, "zzzz").is_empty());
        assert!(of_view(View::Viewer).is_empty());
    }
}
