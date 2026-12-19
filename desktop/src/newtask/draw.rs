//! The new-task sheet drawn in iter-864's picker look: the "new task" tag and the project query
//! on top, the host · agent · task row under it, then the matching projects, one lit.

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, Bounds, Context, Div, FontWeight, Pixels, Window, div, prelude::*, px};

use super::form::Field;
use super::view::NewTaskView;
use crate::agents::composer::Composer;
use crate::fonts::{MONO, SANS};
use crate::theme::{Theme, size as sz};
use crate::typing::{caret_el, draft_text, input_layer};

impl NewTaskView {
    pub(super) fn sheet(
        &mut self,
        focused: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let hidden = self.hold.waits(self.listed);
        let t = Theme::current(window);
        let f = &self.form;
        let on = |field| focused && f.field == field;
        let count = format!("{} / {}", f.matches.len(), f.projects.len());
        let query = self.text(&f.query, on(Field::Project), "", &t);
        let head = div()
            .h(px(sz::OVER_HEAD()))
            .flex()
            .items_center()
            .gap(px(sz::OVER_ROW_X()))
            .pl(px(sz::OVER_INSET() * 1.5))
            .pr(px(sz::OVER_ROW_X()))
            .border_b_1()
            .border_color(t.line)
            .child(tag("new task", &t))
            .child(div().flex_1().min_w_0().overflow_hidden().child(query))
            .child(quiet(&t).child(count));
        let mut card = card(&t, window)
            .child(head)
            .child(self.fields(focused, &t))
            .child(self.list(&t));
        if let Some((note, bad)) = &self.note {
            let colour = if *bad { t.red } else { t.text_2 };
            let line = quiet(&t).px(px(sz::OVER_ROW_X())).pb(px(sz::OVER_INSET()));
            card = card.child(line.text_color(colour).child(note.clone()));
        }
        let card = card.child(input_layer(self.focus.clone(), cx.entity()));
        layer().child(card.when(hidden, |d| d.opacity(0.0)))
    }

    /// `host hub1  agent claude  task …`; the field with the keys on a soft pill.
    fn fields(&self, focused: bool, t: &Theme) -> Div {
        let f = &self.form;
        let on = |field| focused && f.field == field;
        let value = |v: &str, lit: bool| {
            let colour = if lit { t.accent } else { t.text };
            div()
                .text_color(colour)
                .child(v.to_owned())
                .into_any_element()
        };
        let host = if self.host.is_empty() {
            "…"
        } else {
            &self.host
        };
        let agent = value(f.runtime.command(), on(Field::Agent));
        let hint = if self.launching {
            "starting…"
        } else {
            "Enter, then the task"
        };
        let prompt = self.text(&f.prompt, on(Field::Prompt), hint, t);
        div()
            .h(px(sz::OVER_ROW()))
            .flex()
            .items_center()
            .gap(px(sz::OVER_INSET()))
            .px(px(sz::OVER_INSET()))
            .border_b_1()
            .border_color(t.line)
            .child(field("host", false, value(host, false), t))
            .child(field("agent", on(Field::Agent), agent, t))
            .child(
                field("task", on(Field::Prompt), prompt, t)
                    .flex_1()
                    .min_w_0(),
            )
    }

    fn list(&self, t: &Theme) -> Div {
        let f = &self.form;
        let start = (f.sel + 1).saturating_sub(sz::OVER_ROWS);
        let home = std::env::var("HOME").unwrap_or_default();
        let rows = f.matches.iter().enumerate().skip(start).take(sz::OVER_ROWS);
        let rows = rows.map(|(i, &p)| {
            let path = &f.projects[p];
            let shown = match path.strip_prefix(&home) {
                Some(rest) if !home.is_empty() => format!("~{rest}"),
                _ => path.clone(),
            };
            div()
                .h(px(sz::OVER_ROW()))
                .flex()
                .items_center()
                .px(px(sz::OVER_ROW_X() - sz::OVER_INSET()))
                .rounded(px(sz::OVER_CHIP_RADIUS()))
                .when(i == f.sel, |d| d.bg(t.pick_sel))
                .font_family(MONO)
                .text_color(if i == f.sel { t.text } else { t.text_2 })
                .whitespace_nowrap()
                .overflow_hidden()
                .child(shown)
        });
        // as tall as every project needs (all its rows until they came): typing never resizes it
        let tall = match self.listed {
            true => f.projects.len().clamp(1, sz::OVER_ROWS),
            false => sz::OVER_ROWS,
        };
        let empty = f.matches.is_empty().then(|| {
            let words = if f.projects.is_empty() {
                "…"
            } else {
                "no matches"
            };
            quiet(t)
                .px(px(sz::OVER_ROW_X() - sz::OVER_INSET()))
                .child(words)
        });
        div()
            .flex()
            .flex_col()
            .p(px(sz::OVER_INSET()))
            .h(px(tall as f32 * sz::OVER_ROW() + 2.0 * sz::OVER_INSET()))
            .children(rows)
            .children(empty)
    }

    /// A draft's words, the preedit underlined, the caret painted when `on`; else `hint`.
    fn text(&self, c: &Composer, on: bool, hint: &str, t: &Theme) -> AnyElement {
        if !on && c.text.is_empty() {
            return div().text_color(t.text_3).child(hint.to_owned()).into_any();
        }
        caret_text(c, on, t, self.caret.clone())
    }
}

fn caret_text(
    c: &Composer,
    on: bool,
    t: &Theme,
    cell: Rc<Cell<Option<Bounds<Pixels>>>>,
) -> AnyElement {
    let pre = c.preedit().len();
    let text = draft_text(c, t.text);
    let layout = text.layout().clone();
    let caret = on.then(|| caret_el(layout, c.cursor + pre, c.cursor, t.text, cell));
    div()
        .relative()
        .min_h(px(sz::OVER_FONT().1))
        .whitespace_nowrap()
        .child(text)
        .children(caret)
        .into_any()
}

/// A labelled field of the form row, its value in mono as iter-864's; `on` lights it.
fn field(name: &'static str, on: bool, value: AnyElement, t: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(sz::OVER_INSET()))
        .px(px(sz::OVER_INSET()))
        .h(px(sz::OVER_ROW() - 4.0))
        .rounded(px(sz::OVER_CHIP_RADIUS()))
        .when(on, |d| d.bg(t.accent.opacity(sz::OVER_ACCENT_SOFT)))
        .child(quiet(t).font_family(SANS).child(name))
        .child(div().min_w_0().font_family(MONO).child(value))
}

/// The layer a sheet floats on: centred in the stage as iter-864's pickers, as tall as its rows.
pub fn layer() -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
}

/// The sheet: lifted off what is under it, as wide as the window allows.
pub fn card(t: &Theme, window: &Window) -> Div {
    let w = window.viewport_size().width / px(1.0);
    div()
        .relative()
        .w(px(sz::OVER_W().min(w - 2.0 * sz::OVER_MARGIN())))
        .max_h(px(
            window.viewport_size().height / px(1.0) * (1.0 - 2.0 * sz::OVER_TOP)
        ))
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(sz::OVER_RADIUS()))
        .bg(t.page)
        .border_1()
        .border_color(t.line)
        .shadow(crate::theme::shadows(&t.lift))
        .font_family(SANS)
        .text_size(px(sz::OVER_FONT().0))
        .line_height(px(sz::OVER_FONT().1))
        .text_color(t.text)
}

/// The quiet pill naming the sheet.
pub fn tag(label: &'static str, t: &Theme) -> Div {
    div()
        .flex_none()
        .h(px(sz::OVER_TAG_H()))
        .px(px(sz::OVER_INSET()))
        .flex()
        .items_center()
        .rounded(px(sz::OVER_CHIP_RADIUS()))
        .bg(t.line)
        .font_weight(FontWeight::MEDIUM)
        .text_size(px(sz::CAPTION().0))
        .text_color(t.text_2)
        .child(label)
}

/// Caption words in the quiet colour.
pub fn quiet(t: &Theme) -> Div {
    div()
        .flex_none()
        .text_size(px(sz::CAPTION().0))
        .line_height(px(sz::CAPTION().1))
        .text_color(t.text_3)
}
