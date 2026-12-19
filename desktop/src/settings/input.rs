//! The settings sheet's keys: the rows walked and changed, the pages turned, the search typed.

use gpui::{Context, KeyDownEvent, Keystroke, Window};

use super::keyrows::Filter;
use super::pages::{PAGES, Page};
use super::search::Search;
use super::{SettingsEvent, SettingsView, Wait};
use crate::agents::composer::{Composer, Key, edit_key};

impl SettingsView {
    pub(super) fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        cx.notify();
        let ks = &ev.keystroke;
        if self.waits_for_chord() {
            return self.chord(ks, cx);
        }
        let m = &ks.modifiers;
        if m.alt || m.platform {
            return;
        }
        self.reveal = true;
        if self.search.on {
            return self.search_key(ks);
        }
        if self.keys.typing {
            return self.filter_key(ks);
        }
        let (n, keys) = (self.rows(), self.on_keys());
        match (ks.key.as_str(), m.shift) {
            ("escape", _) if self.search.active() => self.clear_search(),
            ("escape", _) if self.keys.found.is_some() => self.keys.found = None,
            ("escape", _) if !self.keys.query.is_empty() => self.keys.query.clear(),
            ("escape" | "q", _) => cx.emit(SettingsEvent::Close),
            ("tab", s) => self.turn(if s { -1 } else { 1 }),
            ("j", true) => self.turn(1),
            ("k", true) => self.turn(-1),
            ("j" | "down", _) => self.walk(1, n),
            ("k" | "up", _) => self.walk(-1, n),
            ("g", false) | ("home", _) => self.row = 0,
            ("g", true) | ("end", _) => self.row = n.saturating_sub(1),
            ("h" | "left", _) => self.change(-1, cx),
            ("l" | "right", _) => self.change(1, cx),
            ("enter", _) if keys => self.wait = Wait::Record,
            ("enter" | "space", _) => self.change(1, cx),
            ("x", _) => self.reset(cx),
            ("/", _) if keys => self.keys.typing = true,
            ("/", _) => self.search.on = true,
            (".", _) if keys => self.wait = Wait::Search,
            ("c", _) if keys => (self.keys.changed, self.row) = (!self.keys.changed, 0),
            ("!", _) | ("1", true) if keys => {
                (self.keys.clashes, self.row) = (!self.keys.clashes, 0);
            }
            ("backspace", _) if keys => self.free(cx),
            _ => {}
        }
    }

    /// A key while the search field has them: Enter (↓, Tab) goes to the results, Esc clears.
    fn search_key(&mut self, ks: &Keystroke) {
        self.row = 0;
        match (ks.modifiers.control, ks.key.as_str()) {
            (false, "escape") | (true, "c" | "[") => self.clear_search(),
            (false, "enter" | "down" | "tab") | (true, "n" | "j") => self.search.on = false,
            _ => edit(&mut self.search.query, ks),
        }
    }

    /// A key while the Keys page's filter has them.
    fn filter_key(&mut self, ks: &Keystroke) {
        self.row = 0;
        match (ks.modifiers.control, ks.key.as_str()) {
            (false, "escape") => (self.keys.typing, self.keys.query) = (false, String::new()),
            (false, "enter" | "down" | "tab") => self.keys.typing = false,
            _ => edit(&mut self.keys.query, ks),
        }
    }

    fn clear_search(&mut self) {
        (self.search, self.row) = (Search::default(), 0);
    }

    /// j / k: a row on, into the next page (the one before: its last row) at the ends.
    fn walk(&mut self, by: isize, n: usize) {
        let to = self.row.saturating_add_signed(by);
        let at = PAGES.iter().position(|p| *p == self.page).unwrap_or(0);
        if to < n && to != self.row {
            self.row = to;
        } else if !self.search.active()
            && let Some(page) = at.checked_add_signed(by).and_then(|i| PAGES.get(i))
        {
            self.go(*page);
            if by < 0 {
                self.row = self.rows().saturating_sub(1);
            }
        }
    }

    pub(super) fn go(&mut self, page: Page) {
        (self.page, self.row, self.wait) = (page, 0, Wait::None);
        (self.search, self.keys) = (Search::default(), Filter::default());
        self.reveal = true;
    }

    /// Tab / J / K: the next page, or while searching the next page's matches.
    fn turn(&mut self, by: isize) {
        if !self.search.active() {
            return self.go(self.page.step(by));
        }
        let shown = self.search.shown(self.page);
        let mut starts = vec![0];
        for g in &shown {
            starts.push(starts[starts.len() - 1] + g.rows.len());
        }
        starts.pop();
        let here = starts.iter().rposition(|s| *s <= self.row).unwrap_or(0) as isize;
        let to = (here + by).rem_euclid(starts.len().max(1) as isize) as usize;
        self.row = starts.get(to).copied().unwrap_or(0);
    }
}

/// A key typed into a one-line field, its caret always at the end.
fn edit(text: &mut String, ks: &Keystroke) {
    let ctrl = ks.modifiers.control;
    let typed = ks.key_char.as_deref().filter(|_| !ctrl).unwrap_or_default();
    let mut draft = Composer::default();
    draft.restore(std::mem::take(text));
    draft.key(edit_key(&ks.key, ctrl).unwrap_or(Key::Char(typed)));
    *text = draft.text;
}
