//! The composer card's two layouts: one row, or the text over a row of buttons (and the probe of
//! the card's width that picks one).

use std::{cell::Cell, rc::Rc};

use gpui::{AnyElement, canvas, div, prelude::*, px};

use crate::theme::size as sz;

/// The card's two layouts: one row (+, text, pill, send), or the text over a row of buttons
/// once it wraps or has a newline.
pub(super) fn arrange(
    card: gpui::Div,
    text: gpui::Div,
    plus: AnyElement,
    pill: Option<AnyElement>,
    send: AnyElement,
    expanded: bool,
) -> gpui::Div {
    if expanded {
        let pad = sz::COMPOSER_PAD();
        card.flex_col()
            .pt(px(sz::COMPOSER_TOP_2ROW()))
            .pb(px(pad))
            .child(text.px(px(sz::COMPOSER_INSET_2ROW())).pb(px(sz::cp(16.0))))
            .child(
                div()
                    .flex()
                    .items_center()
                    .px(px(pad))
                    .child(plus)
                    .child(div().flex_1())
                    .children(pill)
                    .child(div().w(px(sz::cp(6.0))))
                    .child(send),
            )
    } else {
        card.flex_row()
            .items_center()
            .h(px(sz::COMPOSER_H()))
            .px(px(sz::COMPOSER_PAD()))
            .child(plus)
            .child(text.flex_1().pl(px(sz::cp(6.0))).pr(px(sz::COMPOSER_PAD())))
            .children(pill)
            .child(div().w(px(sz::cp(8.0))).flex_none())
            .child(send)
    }
}

/// The card on the column's ground at its bottom corners: the thread that runs on under the
/// card never shows through their rounding.
pub(super) fn grounded(card: gpui::Div, t: &crate::theme::Theme) -> gpui::Div {
    let ground = crate::glass::sheet_bg(t.page, t.backdrop, t.dark);
    let corners = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(sz::COMPOSER_RADIUS()))
        .bg(ground);
    div().relative().child(corners).child(card)
}

/// Keeps `cell` at the card's laid-out width (the one-row text room follows from it).
pub(crate) fn width_probe(cell: Rc<Cell<f32>>) -> impl IntoElement {
    canvas(
        move |b, window, _| {
            let w = f32::from(b.size.width);
            if (cell.get() - w).abs() > 0.25 {
                cell.set(w);
                window.refresh();
            }
        },
        |_, _, _, _| (),
    )
    .absolute()
    .size_full()
}
