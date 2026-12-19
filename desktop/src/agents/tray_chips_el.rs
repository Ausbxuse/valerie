//! The open tray's files as one row of chips (name, +/−; the picked one lifted), sideways
//! scrolling, and under it the picked file's diff in `diff.rs`'s card, sliding in from the side.

use gpui::{AnyElement, Context, Div, IntoElement, div, prelude::*, px};

use super::super::composer_view::ComposerView;
use super::super::diff;
use super::super::tray::Edit;
use super::chips::Chips;
use super::counts;
use crate::fonts::MONO;
use crate::theme::{Theme, size as sz};

/// The mockup's sizes (CSS px at the UI scale): a chip, the row's and the card's insets.
const CHIP_H: f32 = 28.0;
const CHIP_PAD: f32 = 10.0;
const CHIP_RADIUS: f32 = 9.0;
const INSET: f32 = 10.0;
/// The diff's lines scroll past this height; the slide starts this far to the side.
const BODY_MAX: f32 = 300.0;
const SLIDE: f32 = 18.0;

/// The row of chips, and the picked file's diff (or how to pick one), `slide` its motion.
pub fn files_el(
    edits: &[Edit],
    chips: &Chips,
    slide: Option<(f32, f32)>,
    t: &Theme,
    cx: &mut Context<ComposerView>,
) -> Vec<AnyElement> {
    let at = chips.at(edits);
    let row = div()
        .id("tray-chips")
        .track_scroll(&chips.scroll)
        .overflow_x_scroll()
        .flex()
        .gap(px(sz::cp(6.0)))
        .px(px(sz::cp(INSET)))
        .pt(px(sz::cp(4.0)))
        .pb(px(sz::cp(INSET)))
        .children((edits.iter().enumerate()).map(|(i, e)| chip(i, e, at == Some(i), t, cx)));
    let below = match at {
        Some(i) => stage(&edits[i], chips, slide, t),
        None => div()
            .px(px(sz::cp(14.0)))
            .pb(px(sz::cp(INSET)))
            .text_color(t.text_3)
            .child("pick a file to see its diff")
            .into_any_element(),
    };
    vec![row.into_any_element(), below]
}

fn chip(i: usize, e: &Edit, on: bool, t: &Theme, cx: &mut Context<ComposerView>) -> AnyElement {
    let name = e.path.rsplit('/').next().unwrap_or(&e.path).to_owned();
    let ring = if on { t.text.opacity(0.16) } else { t.line };
    div()
        .id(("tray-chip", i))
        .flex()
        .flex_none()
        .items_center()
        .gap(px(sz::cp(7.0)))
        .h(px(sz::cp(CHIP_H)))
        .px(px(sz::cp(CHIP_PAD)))
        .rounded(px(sz::cp(CHIP_RADIUS)))
        .border_1()
        .border_color(ring)
        .text_color(if on { t.text } else { t.text_2 })
        .when(on, |d| d.bg(t.capsule))
        .when(!on, |d| d.hover(|d| d.bg(t.hover)))
        .child(
            div()
                .font_family(MONO)
                .text_size(px(sz::cp(12.0)))
                .child(name),
        )
        .child(counts(e.diff.added, e.diff.removed, t))
        .on_click(cx.listener(move |v, _, _, cx| {
            cx.stop_propagation();
            v.pick_chip(i, cx);
        }))
        .into_any_element()
}

/// The picked file's card (its full path in the header), `slide` (to go, side) moving it in.
fn stage(e: &Edit, chips: &Chips, slide: Option<(f32, f32)>, t: &Theme) -> AnyElement {
    let key = format!("tray-{}", e.path);
    let body_max = Some(sz::cp(BODY_MAX));
    let card = diff::capped(&key, &e.path, &e.diff, t, &chips.copied, body_max);
    let (to_go, side) = slide.unwrap_or((0.0, 0.0));
    let moving: Div = div()
        .relative()
        .left(px(sz::cp(SLIDE) * to_go * side))
        .opacity(1.0 - to_go)
        .child(card);
    div()
        .id("tray-diff")
        .px(px(sz::cp(INSET)))
        .pb(px(sz::cp(INSET)))
        .overflow_hidden()
        .on_click(|_, _, cx| cx.stop_propagation())
        .child(moving)
        .into_any_element()
}
