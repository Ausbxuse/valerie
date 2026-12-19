//! The tray drawn above the composer: one line (plan, edited files, queue, chevron) and, when
//! open, a sheet: the plan's items and the queued prompts (at most `TRAY_MAX` high), then the
//! edited files as chips over the picked file's diff (h / l or ← / → move, Esc shuts).

use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, Div, MouseButton, Stateful, Window, div, prelude::*, px,
};
use valerie_proto::agents::PlanState;

use super::composer_view::ComposerView;
use super::tray::Tray;
use crate::fonts::MONO;
use crate::icons::icon;
use crate::theme::{Theme, shadows, size as sz};

#[path = "tray_chips.rs"]
pub mod chips;
#[path = "tray_chips_el.rs"]
mod chips_el;

impl ComposerView {
    /// The tray's plan, edits and queue, and the model the pill names.
    pub fn set_tray(&mut self, tray: Tray, model: Option<String>, cx: &mut Context<Self>) {
        if (&self.tray, &self.model) != (&tray, &model) {
            (self.tray, self.model) = (tray, model);
            cx.notify();
        }
    }

    pub fn set_tray_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.chips.open = open;
        cx.notify();
    }

    /// Shows the diff of edited file `i`.
    pub(super) fn pick_chip(&mut self, i: usize, cx: &mut Context<Self>) {
        self.chips.pick(i, &self.tray.edits);
        cx.notify();
    }

    /// The conversation's key while the tray is open: h / ← and l / → pick the previous and
    /// next file, Esc shuts it. True when the key was the tray's.
    pub fn tray_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        if !self.chips.open || self.tray.is_empty() {
            return false;
        }
        let files = !self.tray.edits.is_empty();
        match key {
            "escape" => self.chips.open = false,
            "h" | "left" if files => self.chips.step(-1, &self.tray.edits),
            "l" | "right" if files => self.chips.step(1, &self.tray.edits),
            _ => return false,
        }
        cx.notify();
        true
    }

    /// The tray, None while it has nothing to show; a frame asked for while the diff slides.
    pub(super) fn tray_el(
        &mut self,
        t: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if self.tray.is_empty() {
            return None;
        }
        let slide = self.chips.frame(Instant::now());
        if slide.is_some() {
            crate::asks::frame(window, "tray");
        }
        Some(tray_el(&self.tray, &self.chips, slide, t, cx))
    }
}

fn tray_el(
    tray: &Tray,
    chips: &chips::Chips,
    slide: Option<(f32, f32)>,
    t: &Theme,
    cx: &mut Context<ComposerView>,
) -> AnyElement {
    let open = chips.open;
    let list = rows(tray, t);
    let detail = (open && !list.is_empty()).then(|| {
        div()
            .id("composer-tray-detail")
            .px(px(sz::COMPOSER_INSET_2ROW()))
            .pb(px(sz::cp(6.0)))
            .max_h(px(sz::TRAY_MAX()))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .children(list)
    });
    let files = (open && !tray.edits.is_empty())
        .then(|| chips_el::files_el(&tray.edits, chips, slide, t, cx));
    // Shut, only the line's own words have a ground (the thread under the rest of the strip stays
    // readable, the user: "a background strip that blocks chat text"); open, the sheet has one.
    let shut = !open && tray.plan_line().is_none();
    let line = line(tray, open, t)
        .id("composer-tray-line")
        .when(shut, |l| {
            l.bg(t.bg).rounded(px(sz::cp(8.0))).px(px(sz::cp(8.0)))
        })
        .when(open, |l| {
            l.px(px(sz::COMPOSER_INSET_2ROW())).on_click(toggle(cx))
        });
    div()
        .id("composer-tray")
        .mb(px(sz::cp(4.0)))
        .when(!open, |d| d.px(px(sz::COMPOSER_INSET_2ROW())))
        .when(!open && !shut, |d| d.bg(t.bg).rounded(px(sz::cp(8.0))))
        .when(open, |d| {
            let d = d.bg(t.bg_2).rounded(px(sz::cp(15.0))).overflow_hidden();
            // the wheel over the sheet scrolls its diff and lists, never the thread behind it
            let d = d.border_1().border_color(t.edge).shadow(shadows(&t.lift));
            d.occlude()
        })
        .when(shut, |d| d.flex().justify_end())
        .text_size(px(sz::TRAY_FONT()))
        .line_height(px(sz::TRAY_LINE()))
        .text_color(t.text_3)
        .cursor_pointer()
        .child(line)
        .children(detail)
        .children(files.into_iter().flatten())
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .when(!open, |d| d.on_click(toggle(cx)))
        .into_any_element()
}

/// A click opens or shuts the tray.
fn toggle(cx: &mut Context<ComposerView>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    cx.listener(|v, _, _, cx| v.set_tray_open(!v.chips.open, cx))
}

fn glyph(name: &str, t: &Theme) -> gpui::Svg {
    icon(name)
        .size(px(sz::TRAY_ICON()))
        .flex_none()
        .text_color(t.text_3)
}

fn counts(a: u32, d: u32, t: &Theme) -> Div {
    let n = |s: String, c| div().font_family(MONO).text_color(c).child(s);
    div()
        .flex()
        .flex_none()
        .gap(px(sz::cp(4.0)))
        .child(n(format!("+{a}"), if a > 0 { t.green } else { t.text_3 }))
        .child(n(format!("−{d}"), if d > 0 { t.red } else { t.text_3 }))
}

fn group(t: &Theme, name: &str) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(sz::cp(6.0)))
        .child(glyph(name, t))
}

fn line(tray: &Tray, open: bool, t: &Theme) -> Div {
    let gap = px(sz::cp(12.0));
    let mut line = div().flex().items_center().gap(gap).h(px(sz::TRAY_LINE()));
    line = match tray.plan_line() {
        Some(p) => line.child(
            div()
                .flex()
                .items_center()
                .gap(px(sz::cp(6.0)))
                .flex_1()
                .min_w_0()
                .child(glyph("plan", t))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .text_color(t.text_2)
                        .child(p),
                ),
        ),
        // shut, the line is only its words (a pill at the right); open, it spans the card
        None if !open => line,
        None => line.child(div().flex_1()),
    };
    if !tray.edits.is_empty() {
        let (files, a, d) = tray.edit_totals();
        let files = match open {
            true => div().text_color(t.text).child(format!("{files} changed")),
            false => div().text_color(t.text_2).child(files),
        };
        line = line.child(group(t, "diff").child(files).child(counts(a, d, t)));
    }
    if !tray.queue.is_empty() {
        let n = format!("{} queued", tray.queue.len());
        line = line.child(group(t, "queue").child(div().text_color(t.text_2).child(n)));
    }
    let chev = if open { "chev-down" } else { "chev-right" };
    if open && !tray.edits.is_empty() {
        line = line.child(kbd("h l", t));
    }
    line.child(
        icon(chev)
            .size(px(sz::cp(12.0)))
            .flex_none()
            .text_color(t.text_3),
    )
}

fn row(i: usize) -> Stateful<Div> {
    div()
        .id(i)
        .flex()
        .items_center()
        .gap(px(sz::cp(6.0)))
        .h(px(sz::TRAY_ROW()))
        .whitespace_nowrap()
        .overflow_hidden()
}

fn clipped(text: String, colour: gpui::Hsla) -> Div {
    let d = div().flex_1().min_w_0().overflow_hidden().text_ellipsis();
    d.text_color(colour).child(text)
}

fn rows(tray: &Tray, t: &Theme) -> Vec<AnyElement> {
    let mut rows = Vec::new();
    for item in &tray.plan {
        let (mark, colour) = match item.state {
            PlanState::Done => (
                glyph("check", t).text_color(t.green).into_any_element(),
                t.text_3,
            ),
            PlanState::Active => (dot(round(7.0).bg(t.accent)), t.text),
            PlanState::Pending => (dot(round(10.0).border_1().border_color(t.text_3)), t.text_2),
        };
        let text = clipped(item.text.clone(), colour);
        let text = text.when(item.state == PlanState::Done, |d| d.line_through());
        rows.push(row(rows.len()).child(mark).child(text).into_any_element());
    }
    for q in &tray.queue {
        let first = q.lines().next().unwrap_or_default().to_owned();
        let r = row(rows.len()).child(glyph("queue", t));
        rows.push(r.child(clipped(first, t.text_2)).into_any_element());
    }
    rows
}

fn round(css: f32) -> Div {
    div().size(px(sz::cp(css))).rounded_full()
}

/// A round mark centred in an icon's square.
fn dot(mark: Div) -> AnyElement {
    let square = div().size(px(sz::TRAY_ICON())).flex_none().flex();
    square
        .items_center()
        .justify_center()
        .child(mark)
        .into_any_element()
}

/// A key's name in a faint ring (the head's "h l").
fn kbd(keys: &str, t: &Theme) -> Div {
    div()
        .flex_none()
        .px(px(sz::cp(5.0)))
        .rounded(px(sz::cp(4.0)))
        .border_1()
        .border_color(t.line)
        .font_family(MONO)
        .text_size(px(sz::cp(10.5)))
        .line_height(px(sz::cp(16.0)))
        .text_color(t.text_3)
        .child(keys.to_owned())
}
