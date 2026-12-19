//! The preview column beside the `!` rows, in iter-864's look: the session's title and age over
//! a hairline, its first turn, a quiet count of what is left out, its last turns (the user's in
//! the conversation's bubble), and the host and message count at the foot.

use gpui::{AnyElement, Div, div, prelude::*, px};
use valerie_proto::past::Past;

use super::chat::{Chat, Line};
use crate::fonts;
use crate::theme::{Theme, size};

/// The column for `p`: its preview once `chat` has come, "…" until then.
pub fn column(p: &Past, trail: &str, chat: Option<&Chat>, t: &Theme) -> Div {
    let title = if p.title.is_empty() {
        &p.prompt
    } else {
        &p.title
    };
    let head = div()
        .h(px(size::PICK_ROW() + 2.0 * size::PICK_PAD()))
        .flex_none()
        .flex()
        .items_center()
        .px(px(size::PICK_ROW_X()))
        .border_b_1()
        .border_color(t.line)
        .whitespace_nowrap()
        .child(quiet(div().flex_1().min_w_0().text_ellipsis(), t.text_2).child(title.clone()))
        .child(
            div()
                .flex_none()
                .pl(px(size::PICK_ROW_X()))
                .text_size(px(size::CAPTION().0))
                .text_color(t.text_3)
                .child(trail.to_owned()),
        );
    let col = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .border_l_1()
        .border_color(t.line)
        .overflow_hidden()
        .font_family(fonts::SANS)
        .child(head);
    let body = div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .px(px(size::PICK_ROW_X()))
        .pt(px(size::PICK_CHAT_GAP()))
        .pb(px(size::PICK_PAD()));
    let Some(chat) = chat else {
        return col.child(body.child(quiet(div(), t.text_3).child("…")));
    };
    col.child(body.child(turns(chat, t)).child(foot(&chat.foot, t)))
}

fn quiet(d: Div, colour: gpui::Hsla) -> Div {
    d.overflow_hidden()
        .text_size(px(size::SMALL().0))
        .text_color(colour)
}

fn turns(chat: &Chat, t: &Theme) -> Div {
    let gap = (chat.skipped > 0).then(|| {
        let s = if chat.skipped == 1 { "" } else { "s" };
        div()
            .mb(px(size::PICK_CHAT_GAP()))
            .text_size(px(size::CAPTION().0))
            .text_color(t.text_3)
            .child(format!("· · ·  {} more message{s}", chat.skipped))
    });
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .overflow_hidden()
        .text_size(px(size::SMALL().0))
        .line_height(px(size::SMALL().1))
        .text_color(t.text)
        .children(chat.head.iter().map(|l| line(l, t)))
        .children(gap)
        .children(chat.tail.iter().map(|l| line(l, t)))
}

fn line(l: &Line, t: &Theme) -> AnyElement {
    if !l.user {
        return div()
            .mb(px(size::PICK_CHAT_GAP()))
            .child(l.text.clone())
            .into_any_element();
    }
    let (x, y) = size::PICK_CHAT_BUBBLE();
    let bubble = div()
        .px(px(x))
        .py(px(y))
        .rounded(px(size::PICK_CHAT_RADIUS()))
        .bg(t.bubble)
        .text_color(t.bubble_fg)
        .child(l.text.clone());
    div()
        .flex()
        .justify_end()
        .pl(px(size::PICK_CHAT_INDENT()))
        .mb(px(size::PICK_CHAT_GAP()))
        .child(bubble)
        .into_any_element()
}

fn foot(text: &str, t: &Theme) -> Div {
    div()
        .flex_none()
        .pt(px(size::PICK_PAD()))
        .font_family(fonts::MONO)
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_3)
        .whitespace_nowrap()
        .overflow_hidden()
        .text_ellipsis()
        .child(text.to_owned())
}
