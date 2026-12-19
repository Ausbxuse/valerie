//! The composer's round button: the send arrow (faint while the box is empty), or the stop
//! square while the agent works and nothing is typed.

use gpui::{AnyElement, Context, div, prelude::*, px};

use super::composer_view::{ComposerView, Stop};
use crate::icons::icon;
use crate::theme::{Theme, size as sz};

pub fn send_button(v: &ComposerView, t: &Theme, cx: &mut Context<ComposerView>) -> AnyElement {
    let empty = v.composer.is_empty();
    if v.working && empty {
        return stop(t, cx);
    }
    let ready = v.enabled() && !empty;
    round(t)
        .id("composer-send")
        .when(!ready, |d| d.opacity(t.send_empty))
        .when(ready, |d| {
            d.cursor_pointer()
                .on_click(cx.listener(|v, _, _, cx| v.submit(cx)))
        })
        .child(
            icon("arrow-up")
                .size(px(sz::SEND_ICON()))
                .text_color(t.send_fg),
        )
        .into_any_element()
}

/// A click stops the agent's turn.
fn stop(t: &Theme, cx: &mut Context<ComposerView>) -> AnyElement {
    round(t)
        .id("composer-stop")
        .cursor_pointer()
        .on_click(cx.listener(|_, _, _, cx| cx.emit(Stop)))
        .child(
            div()
                .size(px(sz::STOP_SQUARE()))
                .rounded(px(sz::STOP_RADIUS()))
                .bg(t.send_fg),
        )
        .into_any_element()
}

fn round(t: &Theme) -> gpui::Div {
    div()
        .flex_none()
        .size(px(sz::SEND()))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(t.send_bg)
}
