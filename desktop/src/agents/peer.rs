//! Another session's prompt drawn apart from the user's (iter-864 peermsg, mockup B): no
//! bubble; a left row under a 2 px hairline, a small head ("from NAME (another session)") over
//! its words as prose in the secondary ink.

use gpui::{AnyElement, FontWeight, div, prelude::*, px};

use super::{Ctx, media};
use crate::agents::prose_el::reply;
use crate::agents::prose_text::Sel;
use crate::fonts::SANS;
use crate::icons::icon;
use crate::theme::size::{PEER_HEAD, PEER_INSET, SMALL, STEP_ICON, cp};

/// The prompt `from` sent, `text` its Markdown; `key` its row's, `sel` its share of the
/// mouse selection.
pub fn block(from: &str, text: &str, key: &str, cx: &Ctx, sel: &Sel) -> AnyElement {
    let theme = cx.theme;
    let head = div()
        .h(px(PEER_HEAD()))
        .mb(px(cp(6.0)))
        .flex()
        .items_center()
        .gap(px(cp(6.0)))
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .font_family(SANS)
        .text_size(px(SMALL().0))
        .line_height(px(SMALL().1))
        .text_color(theme.text_3)
        .child(
            icon("move")
                .size(px(STEP_ICON()))
                .flex_none()
                .text_color(theme.text_3),
        )
        .child("from")
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.text_2)
                .child(from.to_string()),
        )
        .child(div().min_w_0().text_ellipsis().child("(another session)"));
    let quiet = crate::theme::Theme {
        text: theme.text_2,
        ..theme.clone()
    };
    let words = reply(text, &quiet, key, cx.copied, (sel, &media(cx)));
    div()
        .border_l_2()
        .border_color(theme.line)
        .pl(px(PEER_INSET()))
        .child(head)
        .child(words)
        .into_any_element()
}
