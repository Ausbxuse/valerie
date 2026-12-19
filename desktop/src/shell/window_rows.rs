//! Go to anything's windows, as iter-864's: each one's number and name, its columns in words, its
//! chord; the shown window first, then the one before it, then by number.

use gpui::App;

use super::deskops::Parked;
use super::desks::Desk;
use super::keymap::Action;
use super::sessions::session_of;
use super::shown::folder_name;
use super::strip::{AGENT, Strip};
use super::view::{Shell, Slot};
use crate::browser::view::BrowserView;
use crate::keys::bind;
use crate::picker::item::{Go, Item, Kind};
use crate::todo::view::TodoView;

/// The windows' order in the list: `at` (the shown one), `before`, then as they are.
fn order(n: usize, at: usize, before: Option<usize>) -> Vec<usize> {
    let mut all: Vec<usize> = (0..n).collect();
    all.sort_by_key(|&i| (i != at, Some(i) != before));
    all
}

impl Shell {
    /// A window's name: the one it was given, else its agent's, else its folder's.
    pub(super) fn name_of(&self, d: &Desk<Parked>, cx: &App) -> String {
        let list = &self.agents.read(cx).state().list;
        let agent = (d.agent.as_ref()).and_then(|id| list.iter().find(|a| a.id() == *id));
        let given = d.name.clone().or(agent.map(|a| a.name.clone()));
        // an agent that ended, by the name it had
        let ended = || Some(self.saver.known.get(d.agent.as_ref()?)?.0.clone());
        given
            .or_else(ended)
            .or_else(|| Some(folder_name(d.dir.as_deref()?)))
            .unwrap_or_default()
    }

    /// Window `i`'s strip and its columns' views, shown or parked.
    pub(super) fn window_columns(&self, i: usize) -> (&Strip, &[Slot]) {
        if i == self.desks.at() {
            return (&self.strip, &self.sheets);
        }
        let park = &self.desks.list()[i].park;
        (park.strip(), park.sheets())
    }

    pub(super) fn window_rows(&self, cx: &App) -> Vec<Item> {
        let desks = self.desks.list();
        let all = self.sessions();
        let here = &all[self.desks.at()];
        let keys = bind::current();
        let row = |i: usize| {
            let d = &desks[i];
            // a number is its place among its machine's windows, as the rail and the chords count
            let n = all[..i].iter().filter(|s| **s == all[i]).count();
            let (strip, sheets) = self.window_columns(i);
            let slots = strip
                .ids()
                .filter_map(|id| sheets.iter().find(|s| s.id == id));
            let mut words: Vec<String> = slots
                .filter(|s| s.id != AGENT || d.agent.is_some())
                .map(|s| column_words(s, cx))
                .collect();
            let mut chords = Vec::new();
            match all[i] == *here {
                true => chords = keys.labels(Action::Desk(n)),
                false => words.push(session_of(d)),
            }
            let name = format!("{} {}", n + 1, self.name_of(d, cx));
            let mut it = Item::new(Kind::Window, name, words.join(", "), Go::Window(i));
            it.trail = chords.join("  ");
            it
        };
        order(desks.len(), self.desks.at(), self.desks.before())
            .into_iter()
            .map(row)
            .collect()
    }
}

/// A column as the window's row says it: what it is, a file by its name.
fn column_words(slot: &Slot, cx: &App) -> String {
    let view = slot.sheet.view();
    if slot.id == AGENT {
        return "agent column".into();
    }
    if view.clone().downcast::<BrowserView>().is_ok() {
        return "browser".into();
    }
    if view.downcast::<TodoView>().is_ok() {
        return "todo".into();
    }
    let h = slot.sheet.header(cx);
    match (slot.sheet.icon(cx), folder_name(&h.place).as_str()) {
        ("col-term", _) => "shell · 1 terminal".into(),
        (_, "") => "editor".into(),
        (_, name) if h.mode == "YAZI" => format!("files · {name}"),
        (_, name) => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_window_leads_then_the_one_before() {
        assert_eq!(order(4, 2, Some(0)), [2, 0, 1, 3]);
        assert_eq!(order(3, 0, None), [0, 1, 2]);
    }
}
