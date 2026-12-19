//! Rich notes in every split (iter-864's markdown in nvim splits): each split window showing a note draws that note rendered in its own cells, scrolled on its own; the cursor's window is the view's main rich page.

use gpui::{IntoElement, prelude::*};

use super::live::Live;
use super::view::EditorView;
use super::windows::Place;
use crate::theme::Theme;

impl EditorView {
    /// The rich pages of the split windows other than the cursor's (at `cursor`).
    pub(super) fn other_notes(&self, cursor: Place, theme: &Theme) -> Vec<gpui::AnyElement> {
        let mut scrolls = self.split_notes.borrow_mut();
        let places = &self.screen.wins.places;
        scrolls.retain(|g, _| places.contains_key(g));
        let shown = places
            .iter()
            .filter(|(_, p)| !p.hidden && p.float.is_none());
        let shown = shown.filter(|(_, p)| (p.row, p.col) != (cursor.row, cursor.col));
        let mut out = Vec::new();
        for (g, p) in shown {
            let Some((path, text, lines)) = self.notes.in_split(p.row, p.col) else {
                continue;
            };
            let (scroll, rich) = scrolls.entry(*g).or_default();
            let live = Live::of(
                &rich.read.read(text, lines, Some(path)),
                lines,
                None,
                false,
                None,
            );
            let (at, host) = ((Some(path), 0), self.host.as_deref());
            let note = super::preview::note(&live, at, host, theme, (rich, None), scroll);
            let page = super::preview::in_window(note, *p, self.cell_w, theme);
            out.push(page.id(("split-note", *g)).into_any_element());
        }
        out
    }
}
