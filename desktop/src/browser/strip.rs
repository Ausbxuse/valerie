//! The column's quiet row above the page: the tabs at the right (the old header's look: one icon each, a letter tile until the page
//! sends one, the active one bright, the rest dimmed, "+N" past the slots); and the note shown
//! when there is no browser.

use gpui::{Div, FontWeight, div, img, prelude::*, px};

use super::page::Page;
use super::view::BrowserView;
use crate::theme::{Theme, size as sz};

impl BrowserView {
    /// The row, when there is more than one tab (find's count is the header's).
    pub(super) fn strip(&self, t: &Theme) -> Option<Div> {
        let tabs = self.ring.ordered(&self.tab);
        if tabs.len() < 2 {
            return None;
        }
        let row = div()
            .flex_none()
            .flex()
            .items_center()
            .h(px(sz::BROWSER_TAB_ROW()))
            .px(px(sz::BUBBLE_PAD_X()))
            .text_size(px(sz::GIT_ICON()))
            .text_color(t.bar_muted)
            .child(div().flex_1());
        Some(row.children(tiles(t, &tabs, self.ring.idx())))
    }
}

/// The tab tiles around the active one, at most `BROWSER_TAB_SLOTS`, and how many are left out.
fn tiles(t: &Theme, tabs: &[&Page], active: usize) -> Option<Div> {
    let n = tabs.len();
    if n < 2 {
        return None;
    }
    let shown = n.min(sz::BROWSER_TAB_SLOTS);
    let start = active.saturating_sub((shown - 1) / 2).min(n - shown);
    let cell = |i: usize| {
        let on = i == active;
        div()
            .flex_none()
            .px(px(sz::BROWSER_TAB_PAD()))
            .py(px(2.0))
            .rounded(px(sz::BROWSER_TAB_RADIUS() + 2.0))
            .when(on, |d| d.bg(t.hover))
            .child(tile(t, tabs[i]).when(!on, |d| d.opacity(0.5)))
    };
    let row = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(sz::BROWSER_TAB_GAP()));
    let row = row.children((start..start + shown).map(cell));
    let left = n - shown;
    Some(row.when(left > 0, |r| r.child(format!("+{left}"))))
}

fn tile(t: &Theme, page: &Page) -> Div {
    let d = div()
        .flex_none()
        .size(px(sz::BROWSER_TAB()))
        .rounded(px(sz::BROWSER_TAB_RADIUS()));
    match &page.icon {
        Some(icon) => d.child(img(icon.clone()).size_full()),
        None => d
            .flex()
            .items_center()
            .justify_center()
            .bg(t.bar_muted)
            .text_size(px(sz::BROWSER_TAB_LETTER()))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.bar_frame)
            .child(page.letter().to_string()),
    }
}

/// "The browser stopped." (or why there is none) over its reason and what to do.
pub(super) fn note(t: &Theme, (title, body): &(String, String)) -> Div {
    let lines = body.lines().map(|l| div().child(l.to_string()));
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(px(sz::BROWSER_FIND_GAP()))
        .px(px(sz::BUBBLE_PAD_X()))
        .text_color(t.text_3)
        .child(div().text_color(t.text_2).child(title.clone()))
        .children(lines)
}
