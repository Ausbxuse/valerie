//! The address bar's list, dropped over the top of the page under the address field (iter-864's
//! look: a site tile, the title, a dash, the address, the visit's time; the typed words bold),
//! the keys that move its pick, and Enter's address.

use gpui::{
    AnyElement, App, Context, FontWeight, HighlightStyle, Hsla, Keystroke, MouseButton,
    SharedString, StyledText, div, prelude::*, px,
};

use super::addr::{self, Row};
use super::field::Kind;
use super::marks::Bookmarks;
use super::places::{Places, now_secs};
use super::view::BrowserView;
use crate::icons::icon;
use crate::theme::{Theme, shadows, size as sz};

impl BrowserView {
    /// The rows while the address field is open.
    fn addr_rows(&self, cx: &mut App) -> Option<Vec<Row>> {
        let f = self.field.as_ref().filter(|f| f.kind != Kind::Find)?;
        let marks = Bookmarks::get(cx).list();
        Some(addr::rows(f.query(), &marks, Places::get(cx).history()))
    }

    /// Up, Down, Tab, Ctrl-n / Ctrl-p in the address field: the pick moves; true when it did.
    pub(super) fn addr_key(&mut self, ks: &Keystroke, cx: &mut App) -> bool {
        let Some(n) = self.addr_rows(cx).map(|r| r.len()) else {
            return false;
        };
        let (m, f) = (&ks.modifiers, self.field.as_mut());
        let Some(f) = f else { return false };
        match addr::step(&ks.key, m.control, m.shift, f.sel, n) {
            Some(sel) => f.sel = sel,
            None => return false,
        }
        true
    }

    /// Enter's address: the picked row's, else None (the typed text).
    pub(super) fn addr_pick(&self, cx: &mut App) -> Option<String> {
        let sel = self.field.as_ref()?.sel?;
        Some(self.addr_rows(cx)?.get(sel)?.url().to_string())
    }

    /// The list over the page, while the address field is open.
    pub(super) fn addr_list(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        super::firefox::import(cx);
        let rows = self.addr_rows(cx)?;
        let f = self.field.as_ref()?;
        let words = addr::words(f.query());
        let mut list = div().flex().flex_col().p(px(sz::ADDR_PAD()));
        let caption = |s: &'static str| div().px(px(sz::ADDR_X())).text_color(t.text_3).child(s);
        if words.is_empty() && !rows.is_empty() {
            list = list.child(caption("Recent").text_size(px(sz::CAPTION().0)));
        }
        if rows.is_empty() {
            list = list.child(
                caption("No history yet")
                    .h(px(sz::ADDR_ROW()))
                    .flex()
                    .items_center(),
            );
        }
        let now = now_secs();
        for (i, r) in rows.into_iter().enumerate() {
            let url = r.url().to_string();
            let row = row_el(&r, &words, now, t)
                .when(f.sel == Some(i), |d| {
                    d.bg(t.text.opacity(if t.dark { 0.09 } else { 0.055 }))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |v, _: &gpui::MouseDownEvent, w, cx| {
                        cx.stop_propagation();
                        v.field = None;
                        v.go(url.clone(), w, cx);
                    }),
                );
            list = list.child(row.id(("addr-row", i)));
        }
        let surface = div()
            .absolute()
            .top_0()
            .left_0()
            .w_full()
            .occlude()
            .bg(t.pick_sheet)
            .border_b_1()
            .border_color(t.text.opacity(if t.dark { 0.12 } else { 0.10 }))
            .shadow(shadows(&t.lift))
            .font_family(crate::fonts::SANS)
            .text_size(px(sz::PICK_UI()))
            .text_color(t.text)
            .child(list);
        Some(surface.into_any_element())
    }
}

fn row_el(r: &Row, words: &[String], now: i64, t: &Theme) -> gpui::Div {
    let row = div()
        .h(px(sz::ADDR_ROW()))
        .flex_none()
        .flex()
        .items_center()
        .gap(px(sz::ADDR_X()))
        .px(px(sz::ADDR_X()))
        .rounded(px(sz::PICK_CHIP_RADIUS()))
        .whitespace_nowrap()
        .overflow_hidden()
        .cursor_pointer();
    match r {
        Row::Go { text, search, .. } => {
            let (name, what) = match search {
                true => ("search", "Search with DuckDuckGo"),
                false => ("globe", "Visit"),
            };
            let mark = div().w(px(sz::ADDR_TILE())).flex().justify_center();
            row.child(mark.child(icon(name).text_color(t.text_3)))
                .child(title().child(text.clone()))
                .child(dash(t))
                .child(rest(t).child(what))
        }
        Row::Page(p) | Row::Mark(p) => {
            let shown = addr::display_url(&p.url);
            let name = if p.title.is_empty() {
                shown.clone()
            } else {
                p.title.clone()
            };
            let right = div()
                .flex_none()
                .text_size(px(sz::SMALL().0))
                .text_color(t.text_3);
            let right = match r {
                Row::Mark(_) => right.child(icon("star").text_color(t.text_3)),
                _ => right.child(addr::when(p.t, now)),
            };
            row.child(tile(&shown, t))
                .child(title().child(bold(&name, words, t.text)))
                .child(dash(t))
                .child(rest(t).child(bold(&shown, words, t.text_2)))
                .child(right)
        }
    }
}

/// The dash between a row's title and the rest.
fn dash(t: &Theme) -> gpui::Div {
    div().flex_none().text_color(t.text_3).child("—")
}

/// A row's title, cut at its widest.
fn title() -> gpui::Div {
    div()
        .flex_none()
        .max_w(px(sz::ADDR_TITLE_MAX()))
        .overflow_hidden()
        .text_ellipsis()
}

/// The rest of a row after the dash, in the third ink.
fn rest(t: &Theme) -> gpui::Div {
    div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .text_ellipsis()
        .text_color(t.text_3)
}

/// A site's mark: its name's first letter on a grey tile (iter-864: no favicons in the list).
fn tile(shown: &str, t: &Theme) -> gpui::Div {
    let host = shown.split('/').next().unwrap_or("");
    let name = host.split('.').rev().nth(1).unwrap_or(host);
    let letter = name.chars().find(|c| c.is_alphanumeric());
    let letter = letter
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_default();
    div()
        .size(px(sz::ADDR_TILE()))
        .flex_none()
        .rounded(px(sz::PICK_CHIP_RADIUS()))
        .bg(gpui::hsla(0.0, 0.0, 0.45, 1.0))
        .flex()
        .items_center()
        .justify_center()
        .text_color(gpui::white())
        .text_size(px(sz::CAPTION().0))
        .font_weight(FontWeight::MEDIUM)
        .child(letter)
        .when(t.dark, |d| d.opacity(0.9))
}

/// `text` with the typed words in medium `colour`.
fn bold(text: &str, words: &[String], colour: Hsla) -> StyledText {
    let style = HighlightStyle {
        font_weight: Some(FontWeight::MEDIUM),
        color: Some(colour),
        ..Default::default()
    };
    let hl = addr::spans(text, words)
        .into_iter()
        .map(|(a, b)| (a..b, style));
    StyledText::new(SharedString::from(text.to_string())).with_highlights(hl.collect::<Vec<_>>())
}
