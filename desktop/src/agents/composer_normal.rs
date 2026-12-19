//! The composer in vim's normal mode (the conversation has the keys): the block caret, and the
//! keys that still reach the draft from there: `i a A o` and Enter, `p` / `P`, `X`.

use gpui::{Context, FocusHandle, Window};

use super::composer_view::ComposerView;

impl ComposerView {
    /// The conversation's focus: the caret turns a block (or its outline) as it gains or loses it.
    pub fn set_thread(&mut self, thread: FocusHandle, window: &mut Window, cx: &mut Context<Self>) {
        self.thread_subs = vec![
            cx.on_focus(&thread, window, |_, _, cx| cx.notify()),
            cx.on_blur(&thread, window, |_, _, cx| cx.notify()),
        ];
        self.thread = Some(thread);
    }

    /// None while typing (the bar caret); else the block, hollow when the keys are elsewhere.
    pub(super) fn normal(&self, window: &Window) -> Option<bool> {
        let active = window.is_window_active();
        if active && self.focus_handle().is_focused(window) {
            return None;
        }
        let thread = self.thread.as_ref().is_some_and(|f| f.is_focused(window));
        Some(!(active && thread))
    }

    /// `i a A o`: typing again, the caret at the draft's end.
    pub fn compose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.enabled() {
            self.composer.caret_to_end();
            window.focus(&self.focus_handle(), cx);
        }
    }

    /// Enter in normal mode: sends a draft with words or cards, else starts typing.
    pub fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.composer.is_empty() && self.attached.is_empty() {
            true => self.compose(window, cx),
            false => self.submit(cx),
        }
    }

    /// `p` / `P`: the clipboard after / before the caret (pictures and files become cards).
    pub fn paste_vim(&mut self, after: bool, cx: &mut Context<Self>) {
        if !self.enabled() {
            return;
        }
        if let Some(text) = self.paste_attachments(cx) {
            self.composer.put(&text, after);
        }
        cx.notify();
    }

    /// `X`: drops the draft's cards; false when it had none.
    pub fn clear_cards(&mut self, cx: &mut Context<Self>) -> bool {
        let had = !self.attached.is_empty();
        self.attached.items.clear();
        cx.notify();
        had
    }
}
