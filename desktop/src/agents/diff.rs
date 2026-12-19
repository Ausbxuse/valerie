//! An edit's change as a card: a quiet header (the file, and Copy) over the lines, added ones
//! on a green tint with "+", removed ones on a red tint with "−", gaps as a faint "⋯"; lines
//! wider than the card pan sideways as a code block's (`code_pan`).

use gpui::{
    AnyElement, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use valerie_proto::{Change, Diff, DiffLine};

use super::code_pan;
use super::copy::{self, Copied};
use crate::fonts::{MONO, SANS};
use crate::theme::Theme;
use crate::theme::size::{
    CARD_BUTTON, CARD_HEAD_FONT, CODE_FONT, CODE_LINE, CODE_PAD_X, CODE_PAD_Y, CODE_RADIUS,
    DIFF_SIGN, cp,
};

/// The card of step `key`, whose file is `label` (the thread's steps and the review column).
pub fn card(key: &str, label: &str, diff: &Diff, t: &Theme, copied: &Copied) -> AnyElement {
    capped(key, label, diff, t, copied, None)
}

/// The card, its lines scrolling under the header past `max_h` px (the tray's diff).
pub fn capped(
    key: &str,
    label: &str,
    diff: &Diff,
    t: &Theme,
    copied: &Copied,
    max_h: Option<f32>,
) -> AnyElement {
    let head = head(key, label, diff, t, copied);
    let shown: Vec<String> = diff
        .lines
        .iter()
        .map(|l| l.text.replace('\t', "    "))
        .collect();
    let hl = crate::syntax::file_spans(label, &shown, t.dark);
    let spans = |i: usize| hl.as_ref().and_then(|h| h.get(i));
    let lines = diff
        .lines
        .iter()
        .enumerate()
        .map(|(i, l)| line(l, t, spans(i)));
    // at its widest line's width (the pan lays it out in a row), its tints across the card
    let rows = div()
        .flex_none()
        .min_w_full()
        .flex()
        .flex_col()
        .children(lines);
    div()
        .flex()
        .flex_col()
        .overflow_hidden()
        .rounded(px(CODE_RADIUS()))
        .bg(t.code_bg)
        .border_1()
        .border_color(t.code_ring)
        .child(head)
        .child(
            div()
                .id(SharedString::from(format!("diff-lines-{key}")))
                .when_some(max_h, |d, h| d.max_h(px(h)).overflow_y_scroll())
                .pb(px(CODE_PAD_Y()))
                .font_family(MONO)
                .text_size(px(CODE_FONT()))
                .line_height(px(CODE_LINE()))
                .child(code_pan::pan(&format!("diff-{key}"), rows)),
        )
        .into_any_element()
}

/// The card's header: the file, and Copy (the change's lines, gaps left out).
fn head(key: &str, label: &str, diff: &Diff, t: &Theme, copied: &Copied) -> gpui::Div {
    let text: Vec<&str> = diff
        .lines
        .iter()
        .filter(|l| l.change != Change::Gap)
        .map(|l| l.text.as_str())
        .collect();
    let id = format!("copy-diff-{key}");
    let button = copy::button(id, text.join("\n"), CARD_BUTTON(), copied, t);
    div()
        .h(px(CARD_BUTTON()))
        .pl(px(CODE_PAD_X()))
        .pr(px(cp(8.0)))
        .flex()
        .items_center()
        .justify_between()
        .font_family(SANS)
        .text_size(px(CARD_HEAD_FONT()))
        .text_color(t.text_2)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(label.to_string()),
        )
        .child(button)
}

/// One line: its tint, its sign, its text (in the file's syntax colours).
fn line(l: &DiffLine, t: &Theme, spans: Option<&crate::syntax::Spans>) -> gpui::Div {
    let (sign, fg, bg) = match l.change {
        Change::Added => ("+", t.green, Some(t.diff_add)),
        Change::Removed => ("−", t.red, Some(t.diff_del)),
        Change::Same => ("", t.text, None),
        Change::Gap => ("", t.text_3, None),
    };
    let text = match l.change {
        Change::Gap => "⋯".to_string(),
        _ if l.text.is_empty() => " ".to_string(),
        _ => l.text.replace('\t', "    "),
    };
    let colour = if l.change == Change::Gap {
        t.text_3
    } else {
        t.text
    };
    div()
        .flex()
        .h(px(CODE_LINE()))
        .pl(px(CODE_PAD_X() - DIFF_SIGN()))
        .pr(px(CODE_PAD_X()))
        .whitespace_nowrap()
        .when_some(bg, |d, c| d.bg(c))
        .child(
            div()
                .w(px(DIFF_SIGN()))
                .flex_none()
                .text_color(fg)
                .child(sign),
        )
        .child(
            div()
                .text_color(colour)
                .child(crate::syntax::line(&text, spans)),
        )
}
