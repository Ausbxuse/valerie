//! One setting's row (iter-864's): its title and description with the control at the right, and
//! while focused a ring, its key, variable and default; a setting the environment holds shows a
//! lock and why.

use gpui::{
    AnyElement, Context, Div, FontWeight, HighlightStyle, Hsla, SharedString, StyledText, div,
    prelude::*, px,
};

use super::draw::{INNER, line, well};
use super::page::small;
use super::pages::Setting;
use super::sidebar::dot;
use super::{SettingsView, value};
use crate::fonts::MONO;
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::cp;

/// Under a focused setting the environment holds: its lock, and that the variable wins over the
/// file.
fn locked_note(s: &Setting, t: &Theme) -> Div {
    let why = format!(
        "Set by {} in the environment, which wins over the file. Unset it to change this here.",
        s.env
    );
    div()
        .w_full()
        .text_size(px(cp(12.0)))
        .line_height(px(cp(16.0)))
        .mt(px(cp(6.0)))
        .flex()
        .gap(px(cp(6.0)))
        .text_color(t.status().setting)
        .child(
            icon("lock")
                .flex_none()
                .text_color(t.status().setting)
                .size(px(cp(14.0))),
        )
        .child(div().flex_1().min_w_0().child(why))
}

/// The focused row's ring.
pub(super) fn ring(t: &Theme) -> Hsla {
    t.accent.opacity(if t.dark { 0.55 } else { 0.42 })
}

impl SettingsView {
    /// `text` with the searched words marked.
    fn marked(&self, text: impl Into<SharedString>, t: &Theme) -> StyledText {
        let text = text.into();
        let style = HighlightStyle {
            color: Some(t.accent),
            font_weight: Some(FontWeight::MEDIUM),
            ..Default::default()
        };
        let hits = self.search.hits(&text).into_iter().map(|r| (r, style));
        let hits: Vec<_> = hits.collect();
        StyledText::new(text).with_highlights(hits)
    }

    /// Row `i` (`on`: focused), `first` and `last` of its box.
    pub(super) fn row_el(
        &self,
        s: &'static Setting,
        (i, on): (usize, bool),
        (first, last): (bool, bool),
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (v, locked) = value(s);
        let changed = super::changed(s);
        let title = div()
            .flex()
            .items_center()
            .gap(px(cp(8.0)))
            .whitespace_nowrap()
            .children(changed.then(|| dot(t)))
            .child(self.marked(s.title, t));
        let text = div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .child(title)
            .child(small(t, self.marked(s.desc, t)).mt(px(cp(2.0))))
            .children(on.then(|| self.details(s, t)));
        let lock = || icon("lock").flex_none().text_color(t.status().setting);
        let reset = cx.listener(move |v, _, _, cx| {
            v.row = i;
            v.reset(cx);
            cx.notify();
        });
        let reset = round(t)
            .id("settings-reset")
            .on_click(reset)
            .child(icon("reset").size(px(cp(13.0))).text_color(t.text_3));
        let control = self.control(s, v.as_deref(), (i, on), t, cx);
        let control = div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(cp(8.0)))
            .children(locked.then(|| lock().size(px(cp(16.0)))))
            .children((changed && on).then_some(reset))
            .child(div().when(locked, |d| d.opacity(0.45)).child(control));
        let note = locked_note(s, t);
        let pick = cx.listener(move |v, _, _, cx| {
            (v.row, v.search.on) = (i, false);
            cx.notify();
        });
        boxed(first, last, t)
            .id(i)
            .flex_wrap()
            .when(on, |d| d.bg(t.pick_sel.opacity(0.6)))
            .on_mouse_down(gpui::MouseButton::Left, pick)
            .child(text)
            .child(control)
            .children((on && locked).then_some(note))
            .children(on.then(|| {
                let ring = div().absolute().top_0().left_0().size_full().border_2();
                corners(ring.border_color(self::ring(t)), first, last)
            }))
            .into_any_element()
    }

    /// The focused row's line: its key, variable, default, and when a change applies.
    fn details(&self, s: &Setting, t: &Theme) -> Div {
        div()
            .mt(px(cp(4.0)))
            .flex()
            .flex_wrap()
            .gap_x(px(cp(12.0)))
            .font_family(MONO)
            .text_size(px(cp(11.0)))
            .line_height(px(cp(16.0)))
            .text_color(t.text_3)
            .child(self.marked(s.path(), t))
            .child(s.env)
            .child(format!("default {}", s.label(None)))
            .child("applies at once")
    }
}

/// A round button of the sheet.
pub(super) fn round(t: &Theme) -> Div {
    div()
        .size(px(cp(28.0)))
        .flex_none()
        .rounded_full()
        .bg(well(t))
        .flex()
        .items_center()
        .justify_center()
}

fn corners(d: Div, first: bool, last: bool) -> Div {
    let r = px(INNER());
    d.when(first, |d| d.rounded_t(r))
        .when(last, |d| d.rounded_b(r))
}

/// A row's part of its group's box.
pub(super) fn boxed(first: bool, last: bool, t: &Theme) -> Div {
    let row = div()
        .relative()
        .flex()
        .items_center()
        .gap_x(px(cp(16.0)))
        .px(px(cp(14.0)))
        .py(px(cp(10.0)))
        .min_h(px(cp(56.0)))
        .bg(match t.dark {
            true => gpui::white().opacity(0.05),
            false => gpui::white(),
        })
        .border_color(line(t))
        .border_x_1()
        .border_b_1()
        .when(first, |d| d.border_t_1());
    corners(row, first, last)
}
