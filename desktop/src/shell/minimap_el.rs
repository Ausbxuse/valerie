//! The minimap drawn: its pill (the window's name, a hairline, the blocks and the frame round
//! those on screen) and each column's block.

use gpui::{Div, FontWeight, Hsla, div, prelude::*, px};

use super::Block;
use crate::icons;
use crate::shell::strip::{AGENT, ColId};
use crate::theme::{Theme, size};

/// The pill: the window's name (`cut`: shrinking to the pill's room with an ellipsis), a
/// hairline, then the blocks with the frame round those on screen.
pub(super) fn pill(
    name: &str,
    cut: bool,
    row: &[Block],
    ring: impl IntoElement,
    glyph: impl Fn(ColId) -> &'static str,
    tint: Option<Hsla>,
    theme: &Theme,
) -> Div {
    let edge = theme.bar_fg.opacity(0.1);
    let w = row.last().map_or(0.0, |b| b.x + b.w);
    let els = row.iter().map(|b| block(b, glyph(b.id), tint, theme));
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::MINI_PILL_GAP()))
        .h(px(size::MINI_H() + 2.0 * size::MINI_PAD()))
        .px(px(size::MINI_PAD()))
        .rounded(px(size::MINI_PILL_RADIUS()))
        .bg(theme.bar_fg.opacity(0.055))
        .child(
            div()
                .map(|d| {
                    if cut {
                        d.min_w_0().truncate()
                    } else {
                        d.flex_none()
                    }
                })
                .pl(px(size::MINI_NAME_PAD()))
                .text_size(px(size::BAR_TEXT()))
                .text_color(theme.bar_fg)
                .font_weight(FontWeight::MEDIUM)
                .child(name.to_owned()),
        )
        .child(
            div()
                .flex_none()
                .w(px(1.0))
                .h(px(size::MINI_HAIR_H()))
                .bg(edge),
        )
        .child(
            div()
                .relative()
                .flex_none()
                .w(px(w))
                .h(px(size::MINI_H()))
                .children(els)
                .child(ring),
        )
}

/// The outline of the visible run, relative to the row of blocks.
pub(super) fn frame((x, rw): (f32, f32), theme: &Theme) -> Div {
    let o = size::MINI_FRAME_OUT();
    div()
        .absolute()
        .left(px(x - o))
        .top(px(-o))
        .w(px(rw + 2.0 * o))
        .h(px(size::MINI_H() + 2.0 * o))
        .rounded(px(size::MINI_BLOCK_RADIUS() + o))
        .border(px(1.0))
        .border_color(theme.bar_fg.opacity(0.35))
}

/// One block: raised with its icon when focused (the agent's in its state colour), the edge
/// grey otherwise; faded off screen; an asking agent's unfocused block lined amber.
fn block(b: &Block, glyph: &'static str, tint: Option<Hsla>, theme: &Theme) -> Div {
    let agent = b.id == AGENT;
    let tint = tint.filter(|_| agent);
    let fits = b.w >= size::MINI_GLYPH_FITS();
    let icon = (b.focused && fits).then(|| {
        icons::icon(glyph)
            .size(px(size::MINI_GLYPH()))
            .text_color(tint.unwrap_or(theme.status().work))
    });
    let sliver = tint
        .filter(|c| !b.focused && *c == theme.mark_need)
        .map(|c| {
            div()
                .absolute()
                .left(px(size::MINI_SLIVER_IN()))
                .right(px(size::MINI_SLIVER_IN()))
                .bottom(px(size::MINI_SLIVER()))
                .h(px(size::MINI_SLIVER()))
                .rounded(px(1.0))
                .bg(c)
        });
    // iter-864: the focused block raised as the bars' card (on dark its fill the ink at 22 %),
    // the others the edge grey
    let (card, shadow) = &theme.bar_card;
    let fill = match (b.focused, theme.dark) {
        (true, true) => theme.bar_fg.opacity(0.22),
        (true, false) => *card,
        (false, _) => theme.bar_fg.opacity(0.1),
    };
    div()
        .absolute()
        .left(px(b.x))
        .top_0()
        .w(px(b.w))
        .h(px(size::MINI_H()))
        .rounded(px(size::MINI_BLOCK_RADIUS()))
        .bg(fill)
        .when(b.focused, |d| d.shadow(crate::theme::shadows(shadow)))
        .when(!b.shown, |d| d.opacity(size::MINI_OFF_ALPHA))
        .flex()
        .items_center()
        .justify_center()
        .children(icon)
        .children(sliver)
}
