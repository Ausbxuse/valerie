//! A reply's heading (semibold at its level's size) and quote (a rule per nesting level) elements.

use gpui::{AnyElement, FontWeight, IntoElement, ParentElement, Styled, div, px};

use crate::theme::Theme;
use crate::theme::size::{H1, H2, H3, QUOTE_INSET, QUOTE_RULE, REPLY_FONT, cp};

/// A heading's text at its level's size and line, semibold (iter-864's).
pub fn heading(level: u8, text: AnyElement) -> AnyElement {
    let (size, line) = match level {
        1 => H1(),
        2 => H2(),
        3 => H3(),
        _ => (REPLY_FONT(), cp(24.0)),
    };
    div()
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(size))
        .line_height(px(line))
        .child(text)
        .into_any_element()
}

/// A quote: 8 above the text, 12 under, 24 in from a 4 px rule, on 24; a nested one a rule more
/// per level, each 24 in from the last.
pub fn quote(depth: u8, text: AnyElement, theme: &Theme) -> AnyElement {
    let bar = |inner: AnyElement| {
        div()
            .pl(px(QUOTE_INSET()))
            .border_l(px(QUOTE_RULE()))
            .border_color(theme.rule)
            .child(inner)
            .into_any_element()
    };
    let nested = (0..depth.max(1)).fold(text, |inner, _| bar(inner));
    div()
        .pt(px(cp(8.0)))
        .pb(px(cp(12.0)))
        .line_height(px(cp(24.0)))
        .child(nested)
        .into_any_element()
}
