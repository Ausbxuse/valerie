//! The composer's `+` at its left (opens the `@` menu at the caret) and the model pill at its
//! right (a sparkle and a chevron, the model and effort as its tooltip; a click opens the model menu).

use gpui::{AnyElement, Context, MouseButton, SharedString, div, prelude::*, px};

use super::composer::Key;
use super::composer_view::ComposerView;
use crate::icons::icon;
use crate::shell::rail::Tip;
use crate::theme::{Theme, size as sz};

impl ComposerView {
    pub(super) fn plus_el(&self, t: &Theme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id("composer-plus")
            .flex_none()
            .size(px(sz::SEND()))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .hover(|d| d.bg(t.hover))
            .child(icon("plus").size(px(sz::PLUS_ICON())).text_color(t.text_2))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|v, _, window, cx| {
                let c = &v.composer;
                let spaced = c.cursor == 0 || c.text[..c.cursor].ends_with(char::is_whitespace);
                v.put(if spaced { "@" } else { " @" }, window, cx);
            }))
            .into_any_element()
    }

    pub(super) fn pill_el(&self, t: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let words = SharedString::from(self.pill_words()?);
        let pill = div()
            .id("composer-pill")
            .flex()
            .flex_none()
            .items_center()
            .gap(px(sz::cp(4.0)))
            .h(px(sz::SEND()))
            .px(px(sz::cp(8.0)))
            .rounded(px(sz::cp(8.0)))
            .cursor_pointer()
            .hover(|d| d.bg(t.hover))
            .child(
                icon("sparkle")
                    .size(px(sz::PILL_ICON()))
                    .text_color(t.text_3),
            )
            .child(
                icon("chev-down")
                    .size(px(sz::cp(12.0)))
                    .text_color(t.text_3),
            )
            .tooltip(move |_, cx| cx.new(|_| Tip(words.clone())).into())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|v, _, window, cx| {
                v.toggle_models(cx);
                window.focus(&v.focus_handle(), cx);
            }));
        Some(pill.into_any_element())
    }

    /// The one-row width the `+`, the pill and their gaps take from the text.
    pub(super) fn buttons_w(&self) -> f32 {
        let pill = if self.pill_words().is_some() {
            sz::PILL_W()
        } else {
            0.0
        };
        sz::SEND() + sz::COMPOSER_PAD() * 2.0 + pill
    }

    /// Types `text` at the caret and gives the box the keyboard (its menu follows the text).
    fn put(&mut self, text: &str, window: &mut gpui::Window, cx: &mut Context<Self>) {
        if !self.enabled() {
            return;
        }
        self.composer.key(Key::Paste(text));
        window.focus(&self.focus_handle(), cx);
        cx.notify();
    }
}
