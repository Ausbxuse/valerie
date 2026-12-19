//! The sheet's page (iter-864's boxed lists): its title, then each group's title over its rows
//! joined in one box (row.rs), what a search found, or the Keys page's table.

use gpui::{AnyElement, Context, Div, FontWeight, div, prelude::*, px};

use super::SettingsView;
use super::draw::{HEAD, line};
use super::pages::Page;
use super::row::boxed;
use super::search::Shown;
use crate::theme::Theme;
use crate::theme::size::{self, cp};

/// The width of the rows, centred, and of the Keys page's table.
const ROWS: f32 = 572.0;
const TABLE: f32 = 700.0;

pub(super) fn small(t: &Theme, s: impl IntoElement) -> Div {
    div()
        .text_size(px(cp(12.0)))
        .line_height(px(cp(16.0)))
        .text_color(t.text_3)
        .child(s)
}

impl SettingsView {
    /// The shown page: its title over its rows, held to the old app's width and centred.
    pub(super) fn page_el(&mut self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let groups = self.search.shown(self.page);
        let n: usize = groups.iter().map(|g| g.rows.len()).sum();
        let title = match (self.search.active(), n) {
            (false, _) => self.page.title().to_string(),
            (true, 0) => "No results".into(),
            (true, 1) => "1 result".into(),
            (true, n) => format!("{n} results"),
        };
        let (body, at) = match self.on_keys() {
            true => self.keys_page(t, cx),
            false => self.groups(&groups, t, cx),
        };
        if std::mem::take(&mut self.reveal) {
            match self.row {
                0 => self.scroll.set_offset(gpui::Point::default()),
                _ => self.scroll.scroll_to_item(at),
            }
        }
        let title = div()
            .h(px(cp(HEAD)))
            .flex_none()
            .font_weight(FontWeight::MEDIUM)
            .border_b_1()
            .border_color(line(t))
            .flex()
            .items_center()
            .justify_center()
            .child(title);
        let width = if self.on_keys() { TABLE } else { ROWS };
        let item = |el| {
            let row = div().w(px(cp(width))).max_w_full().child(el);
            div()
                .w_full()
                .flex_none()
                .flex()
                .justify_center()
                .child(row)
        };
        let list = div()
            .id("settings-body")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .pt(px(cp(24.0)))
            .pb(px(cp(32.0)))
            .flex()
            .flex_col()
            .children(body.into_iter().map(item));
        div()
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_col()
            .rounded_tr(px(size::SHEET_RADIUS() - 1.0))
            .bg(t.set_pane)
            .child(title)
            .child(list)
    }

    /// The groups as the list's items, and which one to keep in view (a group's first row: its
    /// title).
    fn groups(
        &self,
        groups: &[Shown],
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> (Vec<AnyElement>, usize) {
        let mut out = Vec::new();
        let (mut i, mut at) = (0, 0);
        for (n, g) in groups.iter().enumerate() {
            let above = if n > 0 { cp(28.0) } else { 0.0 };
            match g.title {
                Some(title) => out.push(heading(title, g.desc, t).mt(px(above)).into_any_element()),
                None => out.push(div().h(px(above)).into_any_element()),
            }
            for (j, s) in g.rows.iter().enumerate() {
                let on = i == self.row && !self.search.on;
                if on {
                    at = out.len() - usize::from(j == 0);
                }
                let ends = (j == 0, j + 1 == g.rows.len());
                out.push(self.row_el(s, (i, on), ends, t, cx));
                i += 1;
            }
        }
        if groups.is_empty() {
            let none = format!("Nothing matches “{}”.", self.search.query.trim());
            let none = div().py(px(cp(48.0))).flex().justify_center().child(none);
            out.push(none.text_color(t.text_3).into_any_element());
        }
        if self.page == Page::Appearance && !self.search.active() {
            out.push(overrides(t).into_any_element());
        }
        (out, at)
    }
}

/// A group's title and line, above its rows.
fn heading(title: &'static str, desc: Option<&'static str>, t: &Theme) -> Div {
    div()
        .mb(px(cp(10.0)))
        .flex()
        .flex_col()
        .child(div().font_weight(FontWeight::MEDIUM).child(title))
        .children(desc.map(|d| small(t, d).mt(px(cp(2.0)))))
}

/// How many colours the user's theme files set (read-only: they are tables, not one value).
fn overrides(t: &Theme) -> Div {
    let n = match crate::theme::overrides::count() {
        0 => "none".to_string(),
        n => n.to_string(),
    };
    let what = "Colours by token name in themes/dark.toml and light.toml.";
    let text = div().flex_1().min_w_0().flex().flex_col();
    boxed(true, true, t)
        .mt(px(cp(28.0)))
        .child(
            text.child("Theme overrides")
                .child(small(t, what).mt(px(cp(2.0)))),
        )
        .child(
            div()
                .flex_none()
                .text_color(t.text_3)
                .child(format!("{n} set · beside config.toml")),
        )
}
