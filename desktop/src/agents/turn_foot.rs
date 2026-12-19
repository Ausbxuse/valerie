//! A finished turn's foot in iter-864's look: copy (the reply), redo (its question back in the
//! reply box) and the turn's "3m 12s · 4.2k tok", always shown, each button filled on hover;
//! and what redo does.

use gpui::{
    AnyElement, IntoElement, ParentElement, StatefulInteractiveElement, Styled, div,
    prelude::FluentBuilder, px,
};

use super::attachments::model::Draft;
use super::copy;
use super::rows::Ctx;
use super::view::AgentsView;
use crate::fonts::SANS;
use crate::theme::size::{FOOT_BUTTON, FOOT_BUTTON_RADIUS, FOOT_WORDS, cp};

/// The foot of the turn keyed `key`: its buttons, then `words`.
pub fn foot(key: &str, words: &str, reply: &str, ask: Option<&str>, cx: &Ctx) -> AnyElement {
    let theme = cx.theme;
    let r = px(FOOT_BUTTON_RADIUS());
    let copy_btn = copy::button(
        format!("copy-reply-{key}"),
        reply.to_owned(),
        FOOT_BUTTON(),
        cx.copied,
        theme,
    )
    .rounded(r);
    let redo = ask.zip(cx.on_redo.clone()).map(|(ask, on)| {
        let ask = ask.to_owned();
        copy::round(format!("redo-{key}").into(), "redo", FOOT_BUTTON(), theme)
            .rounded(r)
            .on_click(move |_, window, app| on(&ask, window, app))
    });
    div()
        .mt(px(cp(9.0)))
        .ml(px(-cp(6.0)))
        .flex()
        .items_center()
        .child(copy_btn)
        .when_some(redo, |d, b| d.child(b))
        .child(
            div()
                .ml(px(cp(8.0)))
                .font_family(SANS)
                .text_size(px(FOOT_WORDS()))
                .text_color(theme.text_3)
                .child(words.to_owned()),
        )
        .into_any_element()
}

impl AgentsView {
    /// Redo: the turn's question back in an empty reply box, to edit and send again (iter-864);
    /// a draft there is kept.
    pub(super) fn redo(&mut self, ask: &str, cx: &mut gpui::Context<Self>) {
        if !self.composer.read(cx).composer.is_empty() {
            self.say("The reply box has a draft; send or clear it first");
            return cx.notify();
        }
        let kept = Draft {
            typed: ask.to_owned(),
            items: Vec::new(),
        };
        self.composer.update(cx, |c, cx| c.restore(kept, cx));
        self.say("Your question is back in the reply box: Enter sends it again");
        cx.notify();
    }
}
