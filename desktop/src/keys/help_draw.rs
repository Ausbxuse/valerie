//! How the keys panel looks: its header, search field, tabs, and the rows as keycaps, the
//! selected one marked and kept in view.

use gpui::{AnyElement, Context, Div, FontWeight, HighlightStyle, StyledText, div, prelude::*, px};

use super::help::KeysHelp;
use super::rows::{self, Row, Section, TABS, Tab};
use super::views::View;
use crate::fonts::MONO;
use crate::icons::icon;
use crate::theme::{Theme, size as sz};

impl KeysHelp {
    pub(super) fn header(&self, t: &Theme) -> Div {
        let name = self.view.map_or("window", View::name);
        let small = |s: String| {
            div()
                .text_size(px(sz::KEYS_SMALL()))
                .text_color(t.text_3)
                .child(s)
        };
        div()
            .h(px(sz::KEYS_HEAD()))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(sz::KEYCAP_X()))
            .px(px(sz::KEYS_X()))
            .child(
                div()
                    .text_size(px(sz::KEYS_TITLE()))
                    .font_weight(FontWeight::MEDIUM)
                    .child("Keys"),
            )
            .child(small(format!("· {name}")))
            .child(small(closes(self.view).into()).ml_auto())
    }

    /// iter-864's field: a filled well, ringed in the accent only while it has the keys, the
    /// caret before the quiet "Search keys" until a query is typed.
    pub(super) fn search_box(&self, focused: bool, t: &Theme) -> Div {
        let caret = focused.then(|| {
            div()
                .flex_none()
                .w(px(1.5))
                .h(px(sz::KEYS_CARET()))
                .ml(px(1.0))
                .bg(t.accent)
        });
        let text = match self.query.is_empty() {
            false => div().text_color(t.text).child(self.query.clone()),
            true => div().text_color(t.text_3).child("Search keys"),
        };
        let text = match focused && self.query.is_empty() {
            true => div()
                .flex()
                .items_center()
                .children(caret)
                .child(text.ml(px(sz::KEYCAP_GAP()))),
            false => div().flex().items_center().child(text).children(caret),
        };
        div()
            .flex_none()
            .mx(px(sz::KEYS_SEARCH_X()))
            .mb(px(sz::KEYS_SEARCH_B()))
            .h(px(sz::KEYS_SEARCH_H()))
            .flex()
            .items_center()
            .gap(px(sz::KEYS_SEARCH_GAP()))
            .px(px(sz::KEYS_TAB_X()))
            .rounded(px(sz::OVER_CHIP_RADIUS()))
            .bg(t.bg_2)
            .when(focused, |d| {
                d.border_1().border_color(t.accent.opacity(0.55))
            })
            .child(
                icon("search")
                    .size(px(sz::KEYS_SEARCH_ICON()))
                    .flex_none()
                    .text_color(t.text_3),
            )
            .child(
                text.flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .whitespace_nowrap(),
            )
    }

    /// The foot: what Tab and Enter do here, and where the keys are rebound.
    pub(super) fn footer(&self, t: &Theme) -> Div {
        div()
            .h(px(sz::KEYS_FOOT()))
            .flex_none()
            .flex()
            .items_center()
            .gap(px(sz::KEYS_FOOT_GAP()))
            .px(px(sz::KEYS_X()))
            .border_t_1()
            .border_color(t.line)
            .text_size(px(sz::KEYCAP_FONT()))
            .text_color(t.text_3)
            .whitespace_nowrap()
            .child(div().mr(px(sz::KEYS_FOOT_GAP())).child("Tab: the tabs"))
            .child("Enter runs a chord")
            .child(div().ml_auto().child("Rebind: Ctrl-, › Keys"))
    }

    pub(super) fn tabs(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let searching = !self.query.trim().is_empty();
        let tab = |tab: Tab| {
            let open = cx.listener(move |this, _, window, cx| {
                this.open_tab(tab);
                window.focus(&this.focus, cx);
                cx.notify();
            });
            let d = div()
                .id(tab.name())
                .on_click(open)
                .h(px(sz::KEYS_TAB_H()))
                .px(px(sz::KEYS_TAB_X()))
                .rounded(px(sz::OVER_CHIP_RADIUS()))
                .flex()
                .items_center()
                .text_size(px(sz::KEYS_SMALL()))
                .border_1();
            match tab == self.tab && !searching {
                true => d.bg(t.text).border_color(t.text).text_color(t.bg),
                false => d.border_color(t.text.opacity(0.16)).text_color(t.text_2),
            }
            .child(tab.name())
        };
        div()
            .flex()
            .flex_none()
            .gap(px(sz::KEYCAP_X()))
            .px(px(sz::KEYS_X() - 2.0))
            .pb(px(sz::KEYCAP_X()))
            .children(TABS.map(tab))
    }

    /// The rows under their headings, the selected one marked and scrolled to.
    pub(super) fn list(&mut self, shown: &[Section], t: &Theme, cx: &mut Context<Self>) -> Div {
        let mut items: Vec<AnyElement> = Vec::new();
        let (mut i, mut at) = (0, 0);
        for (name, rows) in shown {
            items.push(heading(name, t));
            for r in rows {
                let on = i == self.sel;
                if on {
                    at = items.len();
                }
                let pick = cx.listener(move |this, _, _, cx| this.select(i, cx));
                items.push(
                    row(r, on, self.query.trim(), t)
                        .id(i)
                        .on_click(pick)
                        .into_any_element(),
                );
                i += 1;
            }
        }
        if shown.is_empty() {
            let none = format!("No keys match “{}”.", self.query.trim());
            items.push(heading(&none, t));
        }
        if std::mem::take(&mut self.reveal) {
            self.scroll.scroll_to_item(at);
        }
        let list = div()
            .id("keys-list")
            .track_scroll(&self.scroll)
            .size_full()
            .overflow_y_scroll()
            .pb(px(sz::KEYS_X() * 0.8))
            .children(items);
        div().flex_1().min_h_0().child(list)
    }
}

/// The key that closes the panel from `view` (F1 does everywhere).
fn closes(view: Option<View>) -> &'static str {
    match view {
        Some(View::Agent | View::Browser) => "? closes",
        Some(View::Editor) => "g? closes",
        _ => "F1 closes",
    }
}

fn heading(name: &str, t: &Theme) -> AnyElement {
    div()
        .px(px(sz::KEYS_X()))
        .pt(px(sz::KEYS_X() * 0.7))
        .pb(px(sz::KEYCAP_GAP()))
        .text_size(px(sz::KEYS_GROUP()))
        .text_color(t.text_3)
        .child(name.to_string())
        .into_any_element()
}

/// `text` with the searched part marked.
fn marked(text: &str, query: &str, t: &Theme) -> StyledText {
    let style = HighlightStyle {
        color: Some(t.accent),
        font_weight: Some(FontWeight::MEDIUM),
        ..Default::default()
    };
    let hits = rows::hits(text, query).into_iter().map(|r| (r, style));
    StyledText::new(text.to_string()).with_highlights(hits.collect::<Vec<_>>())
}

fn row(r: &Row, on: bool, query: &str, t: &Theme) -> Div {
    let cell = div()
        .flex_1()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap();
    div()
        .h(px(sz::KEYS_ROW()))
        .flex_none()
        .flex()
        .items_center()
        .px(px(sz::KEYS_X()))
        .when(on, |d| d.bg(t.pick_sel))
        .child(cell.text_ellipsis().child(marked(&r.what, query, t)))
        .child(keycaps(&r.keys, t))
}

fn keycaps(keys: &str, t: &Theme) -> Div {
    let (bg, edge) = if t.dark { (0.08, 0.13) } else { (0.045, 0.14) };
    let cap = |k: &str| {
        div()
            .min_w(px(sz::KEYCAP()))
            .h(px(sz::KEYCAP()))
            .px(px(sz::KEYCAP_X()))
            .rounded(px(sz::OVER_CHIP_RADIUS()))
            .bg(t.text.opacity(bg))
            .border_1()
            .border_color(t.text.opacity(edge))
            .flex()
            .items_center()
            .justify_center()
            .font_family(MONO)
            .text_size(px(sz::KEYCAP_FONT()))
            .text_color(t.text_2)
            .child(k.to_string())
    };
    let caps = keys.split(' ').filter(|k| !k.is_empty()).map(cap);
    let row = div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(sz::KEYCAP_GAP()));
    row.pl(px(sz::KEYS_TAB_X())).children(caps)
}
