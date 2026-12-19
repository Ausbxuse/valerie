//! The todo column drawn in iter-864's look: the day and its counts with the history button,
//! Home.md's headings, tasks and thoughts in the file's order (a round box, done words struck
//! through), the line being typed with its caret, or the kept versions.

use chrono::{Local, NaiveDateTime};
use gpui::{AnyElement, Context, Div, FontWeight, SharedString, Window, div, prelude::*, px};
use valerie_proto::vault::{LineKind, TodoLine, Version};

use super::state::{Edit, History, is_drawn};
use super::view::TodoView;
use crate::fonts;
use crate::icons::icon;
use crate::theme::{Theme, size as sz};
use crate::typing::{caret_el, draft_text, input_layer};

/// Open tasks at most two levels deep, and those done `today`, as the phone counts them.
pub fn counts(lines: &[TodoLine], today: &str) -> (usize, usize) {
    let todos = || {
        lines
            .iter()
            .filter(|l| l.done.is_some() && !l.text.is_empty() && l.depth <= 2)
    };
    let open = todos().filter(|l| l.done == Some(false)).count();
    let done = todos()
        .filter(|l| l.done_on.as_deref() == Some(today))
        .count();
    (open, done)
}

/// A kept version's name (`2026-12-13 140205.md`) as `Sat 13 Dec 14:02`.
pub fn when(name: &str) -> String {
    let stamp = name.get(..17).unwrap_or_default();
    NaiveDateTime::parse_from_str(stamp, "%Y-%m-%d %H%M%S").map_or_else(
        |_| name.to_string(),
        |t| t.format("%a %-d %b %H:%M").to_string(),
    )
}

impl TodoView {
    pub(super) fn body(&self, focused: bool, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let t = Theme::current(window);
        let rows = match &self.state.history {
            Some(h) => self.history_rows(&t, h, focused),
            None => self.rows(&t, focused),
        };
        let waiting = self.state.history.as_ref().is_some_and(|h| h.loading);
        let quiet = match (&self.state.error, waiting || !self.state.loaded) {
            (Some(e), _) => Some(e.clone()),
            (None, true) => Some("\u{2026}".into()),
            _ => None,
        };
        let list = div()
            .id("todo-list")
            .track_scroll(&self.scroll)
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .pb(px(sz::TODO_PAD_X()))
            .flex()
            .flex_col()
            .children(rows);
        div()
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.page)
            .font_family(fonts::SANS)
            .text_color(t.text)
            .text_size(px(sz::REPLY_FONT()))
            .line_height(px(sz::REPLY_LINE()))
            .child(self.head(&t, cx))
            .children(quiet.map(|q| div().px(px(sz::TODO_PAD_X())).text_color(t.text_3).child(q)))
            .child(list)
            .when(self.state.edit.is_some(), |d| {
                d.child(input_layer(self.focus.clone(), cx.entity()))
            })
    }

    /// The day and its counts (or "History"), and the history button.
    fn head(&self, t: &Theme, cx: &mut Context<Self>) -> Div {
        let now = Local::now();
        let (open, done) = counts(&self.state.lines, &now.format("%Y-%m-%d").to_string());
        let history = self.state.history.is_some();
        let title = if history {
            "History".into()
        } else {
            now.format("%a %-d %b").to_string()
        };
        let tally = match done {
            0 => format!("\u{25cb} {open}"),
            _ => format!("\u{25cb} {open}\u{2002}\u{2713} {done}"),
        };
        let button = div()
            .id("todo-history")
            .flex_none()
            .size(px(sz::TODO_BUTTON()))
            .rounded_full()
            .bg(t.bg_2)
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(
                icon("history")
                    .size(px(sz::TODO_ICON()))
                    .text_color(t.text_2),
            )
            .on_click(cx.listener(|v, _, _, cx| {
                if v.state.history.take().is_none() {
                    let todo = v.state.key("h", true);
                    v.run(todo, cx);
                }
                cx.notify();
            }));
        div()
            .flex_none()
            .flex()
            .items_center()
            .gap(px(sz::TODO_GAP()))
            .px(px(sz::TODO_PAD_X()))
            .pt(px(sz::TODO_HEAD_TOP()))
            .pb(px(sz::TODO_HEAD_BELOW()))
            .child(title_el(title))
            .when(!history && self.state.loaded, |d| {
                d.child(
                    div()
                        .text_size(px(sz::TODO_CAPTION()))
                        .text_color(t.text_2)
                        .child(tally),
                )
            })
            .child(div().flex_1())
            .child(button)
    }

    fn rows(&self, t: &Theme, focused: bool) -> Vec<AnyElement> {
        let s = &self.state;
        let typed = s.edit.as_ref().filter(|e| e.line.is_none());
        let after = typed.and_then(|e| e.after.as_ref()).map(|a| a.line);
        let editing = s
            .edit
            .as_ref()
            .and_then(|e| e.line.as_ref())
            .map(|a| a.line);
        let sel = s.selected().filter(|_| focused && s.edit.is_none());
        let mut out = Vec::new();
        let new = |e: &Edit| {
            let lead = (!e.note).then(|| tick(t, false));
            row(t, lead, self.field(t, e, focused), 0, false)
        };
        for (i, l) in s.lines.iter().enumerate() {
            if l.kind == LineKind::Heading && is_drawn(l) {
                let gap = if out.is_empty() {
                    0.0
                } else {
                    sz::TODO_TITLE_ABOVE()
                };
                out.push(
                    title_el(l.text.clone())
                        .px(px(sz::TODO_PAD_X()))
                        .mt(px(gap))
                        .into_any(),
                );
            } else if is_drawn(l) {
                let body = match s.edit.as_ref().filter(|_| editing == Some(i)) {
                    Some(e) => self.field(t, e, focused),
                    None => words(t, l),
                };
                let lead = l.done.map(|done| tick(t, done));
                out.push(row(t, lead, body, l.depth, sel == Some(i)));
            }
            if let Some(e) = typed.filter(|_| after == Some(i)) {
                out.push(new(e));
            }
        }
        if let Some(e) = typed.filter(|_| after.is_none()) {
            out.push(new(e));
        }
        out
    }

    fn history_rows(&self, t: &Theme, h: &History, focused: bool) -> Vec<AnyElement> {
        let row_of = |(i, v): (usize, &Version)| {
            let right = div()
                .flex_none()
                .text_size(px(sz::TODO_CAPTION()))
                .text_color(t.text_2)
                .child(when(&v.name));
            let body = div()
                .flex()
                .gap(px(sz::TODO_GAP()))
                .child(div().flex_1().child(v.summary.clone()))
                .child(right);
            row(t, None, body.into_any(), 0, focused && i == h.sel)
        };
        h.versions.iter().enumerate().map(row_of).collect()
    }

    /// The words being typed, the preedit underlined, the caret painted over them.
    fn field(&self, t: &Theme, e: &Edit, focused: bool) -> AnyElement {
        let c = &e.draft;
        let pre = c.preedit().len();
        let text = draft_text(c, t.text);
        let layout = text.layout().clone();
        let colour = if focused { t.accent } else { t.text_3 };
        let caret = caret_el(layout, c.cursor + pre, c.cursor, colour, self.caret.clone());
        div()
            .relative()
            .min_h(px(sz::REPLY_LINE()))
            .child(text)
            .child(caret)
            .into_any()
    }
}

fn title_el(text: impl Into<SharedString>) -> Div {
    div()
        .flex_none()
        .pt(px(sz::cp(8.0)))
        .pb(px(sz::cp(6.0)))
        .text_size(px(sz::TODO_TITLE().0))
        .line_height(px(sz::TODO_TITLE().1))
        .font_weight(FontWeight::SEMIBOLD)
        .child(text.into())
}

fn words(t: &Theme, l: &TodoLine) -> AnyElement {
    let done = l.done == Some(true);
    div()
        .when(done, |d| d.text_color(t.text_3).line_through())
        .child(l.text.clone())
        .into_any()
}

/// A task's box: a ring, or filled with a tick.
fn tick(t: &Theme, done: bool) -> Div {
    div()
        .size(px(sz::TODO_TICK()))
        .rounded_full()
        .border_1()
        .border_color(if done { t.accent } else { t.text_2 })
        .flex()
        .items_center()
        .justify_center()
        .when(done, |d| {
            d.bg(t.accent).child(
                icon("tick")
                    .size(px(sz::TODO_TICK_MARK()))
                    .text_color(t.page),
            )
        })
}

/// One row: its box, its words; indented by its depth, lit when selected.
fn row(t: &Theme, lead: Option<Div>, body: AnyElement, depth: usize, lit: bool) -> AnyElement {
    let indent = sz::TODO_PAD_X() + depth.min(8) as f32 * sz::TODO_DEPTH();
    div()
        .flex_none()
        .flex()
        .items_start()
        .gap(px(sz::TODO_GAP()))
        .pl(px(indent))
        .pr(px(sz::TODO_PAD_X()))
        .when(lit, |d| d.bg(t.accent.opacity(sz::TODO_LIT)))
        .children(lead.map(|l| {
            div()
                .flex_none()
                .h(px(sz::REPLY_LINE()))
                .flex()
                .items_center()
                .child(l)
        }))
        .child(div().flex_1().min_w_0().child(body))
        .into_any()
}
