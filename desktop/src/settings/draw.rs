//! The settings sheet (iter-864's B2 sheet): a centred opaque sheet over the window, its sidebar
//! (sidebar.rs) beside the page (page.rs), and the foot with the count of changed settings and
//! the keys; the sheet's shared lengths and fills.

use gpui::{Div, FontWeight, Hsla, Window, div, prelude::*, px};

use super::{SettingsEvent, SettingsView, Wait, changed};
use crate::fonts::{MONO, SANS};
use crate::theme::Theme;
use crate::theme::size::{self as sz, cp};

// iter-864's settings sheet lengths (its mockup px; `cp` applies the UI scale).
const W: f32 = 1000.0;
const H: f32 = 648.0;
pub(super) const SIDE: f32 = 236.0;
pub(super) const HEAD: f32 = 48.0;

/// A chip's, button's or row highlight's corners, and a box's inside the sheet.
#[allow(non_snake_case)]
pub(super) fn CHIP() -> f32 {
    cp(7.5)
}
#[allow(non_snake_case)]
pub(super) fn INNER() -> f32 {
    cp(15.0)
}

/// A control's or keycap's fill.
pub(super) fn well(t: &Theme) -> Hsla {
    match t.dark {
        true => gpui::white().opacity(0.08),
        false => gpui::black().opacity(0.06),
    }
}

/// The sheet's hairlines.
pub(super) fn line(t: &Theme) -> Hsla {
    match t.dark {
        true => gpui::white().opacity(0.07),
        false => gpui::black().opacity(0.075),
    }
}

impl SettingsView {
    /// The foot: how many settings differ from their defaults, and the keys.
    fn foot(&self, t: &Theme) -> Div {
        let changed = super::pages::all().filter(|s| changed(s)).count();
        let keys: &[(&str, &str)] = match self.on_keys() {
            _ if self.search.on => &[("⏎", "results"), ("esc", "clear")],
            true if self.wait != Wait::None => &[("esc", "cancel")],
            true if self.keys.typing => &[("⏎", "results"), ("esc", "clear")],
            true => &[
                ("j k", "move"),
                ("⏎", "record"),
                ("⌫", "free"),
                ("x", "reset"),
                ("/", "filter"),
                (".", "by chord"),
                ("c !", "changed, clashes"),
                ("esc", "close"),
            ],
            false => &[
                ("j k", "move"),
                ("h l", "change"),
                ("⏎", "edit"),
                ("x", "reset"),
                ("tab", "section"),
                ("/", "search"),
                ("esc", "close"),
            ],
        };
        let kbd = |k: &str| {
            div()
                .px(px(cp(5.0)))
                .rounded(px(CHIP()))
                .bg(well(t))
                .font_family(MONO)
                .text_size(px(cp(11.0)))
                .line_height(px(cp(16.0)))
                .text_color(t.text_2)
                .child(k.to_string())
        };
        let hint = |(k, what): &(&str, &str)| {
            let d = div().flex().items_center().gap(px(cp(5.0)));
            d.child(kbd(k)).child(what.to_string())
        };
        let hints = div().ml_auto().flex().items_center().gap(px(cp(14.0)));
        div()
            .h(px(cp(42.0)))
            .flex_none()
            .flex()
            .items_center()
            .px(px(cp(16.0)))
            .border_t_1()
            .border_color(line(t))
            // The sheet clips to its box, not its rounding: a ground at a corner rounds itself.
            .rounded_b(px(sz::SHEET_RADIUS() - 1.0))
            .bg(t.set_pane)
            .text_size(px(cp(12.0)))
            .text_color(t.text_3)
            .whitespace_nowrap()
            .child(format!("{changed} changed"))
            .child(hints.children(keys.iter().map(hint)))
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut gpui::Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let pane = self.page_el(&t, cx);
        let body = div()
            .flex_1()
            .min_h_0()
            .flex()
            .child(self.sidebar(&t, cx))
            .child(pane);
        let sheet = div()
            .id("settings-sheet")
            .occlude()
            .cursor_default()
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(SettingsEvent::Close)))
            .w(px(cp(W)))
            .h(px(cp(H)))
            .max_w_full()
            .max_h_full()
            .flex()
            .flex_col()
            .rounded(px(sz::SHEET_RADIUS()))
            .overflow_hidden()
            .border_1()
            .border_color(t.text.opacity(0.10))
            .bg(t.set_sheet)
            .shadow(crate::theme::shadows(&t.set_lift))
            .font_family(SANS)
            .text_size(px(cp(13.0)))
            .line_height(px(cp(20.0)))
            .text_color(t.text)
            .font_weight(FontWeight::NORMAL)
            .child(body)
            .child(self.foot(&t));
        div()
            .id("settings")
            .key_context("Settings")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .absolute()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .p(px(sz::SHEET_MARGIN()))
            .pt(px(2.0 * sz::SHEET_MARGIN()))
            .child(sheet)
    }
}
