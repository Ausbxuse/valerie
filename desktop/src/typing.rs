//! What every text input draws: the layer that hands the platform's typing to a view (see
//! `typed`), a draft's words with the input method's preedit underlined, and the caret over them
//! (a bar while typing; vim's block, or its outline, while the keys are in normal mode or elsewhere).

use std::{cell::Cell, rc::Rc};

use gpui::{
    BorderStyle, Bounds, Entity, FocusHandle, Hsla, IntoElement, Pixels, SharedString, Styled,
    StyledText, TextAlign, TextLayout, TextRun, UnderlineStyle, canvas, fill, font, outline, point,
    px, size,
};

use crate::agents::composer::Composer;
use crate::fonts::SANS;

/// A full-size layer that makes `view` the window's input handler while `focus` is focused
/// (gpui takes the handler only during paint).
pub fn input_layer<V: crate::typed::Typed>(
    focus: FocusHandle,
    view: Entity<V>,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            window.handle_input(&focus, crate::typed::Handler::new(view, bounds), cx);
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// A run of `len` bytes of the app's text in `colour`.
pub fn run(len: usize, colour: Hsla, underline: Option<UnderlineStyle>) -> TextRun {
    TextRun {
        len,
        font: font(SANS),
        color: colour,
        background_color: None,
        underline,
        strikethrough: None,
    }
}

/// The draft's shown words in `colour`, the preedit (after the cursor) underlined.
pub fn draft_text(c: &Composer, colour: Hsla) -> StyledText {
    let shown = c.shown();
    let pre = c.preedit().len();
    let line = UnderlineStyle {
        thickness: px(1.0),
        color: Some(colour),
        wavy: false,
    };
    let runs = [
        (c.cursor, None),
        (pre, Some(line)),
        (shown.len() - c.cursor - pre, None),
    ];
    let runs: Vec<TextRun> = runs
        .into_iter()
        .filter(|(len, _)| *len > 0)
        .map(|(len, underline)| run(len, colour, underline))
        .collect();
    StyledText::new(SharedString::from(shown)).with_runs(runs)
}

/// A steady bar at byte `at` of the laid-out text, on whole device pixels; records the
/// input method's cursor rectangle at `ime_at` (where the preedit starts).
pub fn caret_el(
    layout: TextLayout,
    at: usize,
    ime_at: usize,
    colour: Hsla,
    cell: Rc<Cell<Option<Bounds<Pixels>>>>,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, _| {
            let lh = layout.line_height();
            if let Some(p) = layout.position_for_index(ime_at) {
                cell.set(Some(Bounds::new(p, size(px(2.0), lh))));
            }
            let Some(p) = layout.position_for_index(at) else {
                return;
            };
            let s = window.scale_factor();
            let w = (1.5 * s).round().max(1.0) / s;
            let x = ((f32::from(p.x) - w * 0.5) * s).round() / s;
            let h = lh * 0.8;
            let bar = Bounds::new(point(px(x), p.y + (lh - h) * 0.5), size(px(w), h));
            window.paint_quad(fill(bar, colour));
        },
    )
    .absolute()
    .size_0()
}

/// Normal mode's caret, vim's block: the letter at byte `at` of `text` (as laid out) filled in
/// `colour` and drawn again in `letter`, a letter's room past the end; `hollow` only outlines it
/// (the keys are in another column or window).
pub fn block_el(
    layout: TextLayout,
    text: SharedString,
    at: usize,
    (colour, letter): (Hsla, Hsla),
    font_px: f32,
    hollow: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |_, _, window, cx| {
            let lh = layout.line_height();
            let at = at.min(text.len());
            let Some(p) = layout.position_for_index(at) else {
                return;
            };
            let under = text[at..].chars().next();
            let next = under.and_then(|c| layout.position_for_index(at + c.len_utf8()));
            let w = match next {
                Some(q) if q.y == p.y && q.x > p.x => q.x - p.x,
                _ => px(font_px * 0.55),
            };
            let h = lh * 0.8;
            let cell = Bounds::new(point(p.x, p.y + (lh - h) * 0.5), size(w, h));
            if hollow {
                return window.paint_quad(outline(cell, colour, BorderStyle::Solid));
            }
            window.paint_quad(fill(cell, colour));
            if let Some(c) = under.filter(|c| !c.is_whitespace()) {
                let ch = SharedString::from(c.to_string());
                let runs = [run(ch.len(), letter, None)];
                let line = window
                    .text_system()
                    .shape_line(ch, px(font_px), &runs, None);
                let _ = line.paint(p, lh, TextAlign::Left, None, window, cx);
            }
        },
    )
    .absolute()
    .size_0()
}
