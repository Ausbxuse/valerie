//! The sheet's sidebar (iter-864's): the search button and title, the search field while it is
//! used, and the pages, each with its icon, a dot when a setting on it is changed, and while
//! searching its matches.

use gpui::{Context, Div, FontWeight, div, prelude::*, px};

use super::draw::{CHIP, HEAD, SIDE, line, well};
use super::pages::{PAGES, Page};
use super::search::matches;
use super::{SettingsView, changed};
use crate::fonts::MONO;
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::cp;

impl SettingsView {
    pub(super) fn sidebar(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let search = cx.listener(|v, _, _, cx| {
            v.search.on = true;
            cx.notify();
        });
        let on = self.search.on;
        let button = div()
            .id("settings-search")
            .absolute()
            .left(px(cp(10.0)))
            .top(px(cp(9.0)))
            .size(px(cp(30.0)))
            .rounded(px(CHIP()))
            .flex()
            .items_center()
            .justify_center()
            .when(on, |d| d.bg(well(t)))
            .on_click(search)
            .child(icon("search").size(px(cp(16.0))).text_color(if on {
                t.text
            } else {
                t.text_2
            }));
        let head = div()
            .h(px(cp(HEAD)))
            .flex_none()
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .font_weight(FontWeight::MEDIUM)
            .child(button)
            .child("Settings");
        let field = (on || self.search.active()).then(|| self.search_box(t));
        let mut nav = div().flex().flex_col().px(px(cp(8.0))).py(px(cp(4.0)));
        for p in PAGES {
            let sep = div().h(px(1.0)).mx(px(cp(10.0))).my(px(cp(6.0)));
            nav = nav
                .children(p.sep().then(|| sep.bg(line(t))))
                .child(self.nav_row(p, t, cx));
        }
        div()
            .w(px(cp(SIDE)))
            .flex_none()
            .h_full()
            .flex()
            .flex_col()
            .border_r_1()
            .border_color(line(t))
            .child(head)
            .children(field)
            .child(nav)
    }

    fn nav_row(&self, p: Page, t: &Theme, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let q = self.search.active();
        let here = match (q, self.setting()) {
            (true, s) => s.is_some_and(|s| p.rows().any(|r| std::ptr::eq(r, s))),
            (false, _) => p == self.page,
        };
        let hits = p.rows().filter(|s| matches(s, p, &self.search.query));
        let hits = if q { hits.count() } else { 0 };
        let count = div()
            .ml_auto()
            .font_family(MONO)
            .text_size(px(cp(11.0)))
            .text_color(t.text_3)
            .child(hits.to_string());
        let open = cx.listener(move |v, _, _, cx| {
            v.go(p);
            cx.notify();
        });
        div()
            .id(p.title())
            .h(px(cp(36.0)))
            .px(px(cp(10.0)))
            .rounded(px(CHIP()))
            .flex()
            .items_center()
            .whitespace_nowrap()
            .when(here, |d| d.bg(t.pick_sel))
            .when(q && hits == 0, |d| d.opacity(0.38))
            .on_click(open)
            .child(
                icon(p.icon())
                    .size(px(cp(16.0)))
                    .flex_none()
                    .text_color(t.text_2),
            )
            .child(div().ml(px(cp(12.0))).child(p.title()))
            .children(p.rows().any(changed).then(|| dot(t).ml(px(cp(8.0)))))
            .children(q.then_some(count))
    }

    fn search_box(&self, t: &Theme) -> Div {
        let on = self.search.on;
        let caret = div()
            .flex_none()
            .w(px(1.5))
            .h(px(cp(15.0)))
            .ml(px(1.0))
            .bg(t.accent);
        let key = div()
            .font_family(MONO)
            .text_size(px(cp(11.0)))
            .line_height(px(cp(16.0)))
            .text_color(t.text_3)
            .px(px(cp(5.0)))
            .rounded(px(CHIP()))
            .border_1()
            .border_color(line(t))
            .child("esc");
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .whitespace_nowrap()
            .overflow_hidden()
            .child(self.search.query.clone())
            .children(on.then_some(caret));
        div()
            .mx(px(cp(12.0)))
            .mb(px(cp(8.0)))
            .h(px(cp(32.0)))
            .flex_none()
            .px(px(cp(10.0)))
            .rounded(px(CHIP()))
            .flex()
            .items_center()
            .gap(px(cp(8.0)))
            .bg(if on { t.bg } else { well(t) })
            .when(on, |d| d.border_2().border_color(super::row::ring(t)))
            .child(icon("search").size(px(cp(16.0))).text_color(t.text_3))
            .child(text)
            .child(key)
    }
}

/// The mark of a changed setting.
pub(super) fn dot(t: &Theme) -> Div {
    div()
        .flex_none()
        .size(px(cp(6.0)))
        .rounded_full()
        .bg(t.accent)
}
