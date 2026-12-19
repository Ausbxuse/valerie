//! Where an opened agent's keys go: the composer in insert mode, else the thread (normal mode),
//! as iter-864's pane; taken only from its own thread or from nowhere, so a column beside it
//! that holds the keys (a terminal) keeps them.

use gpui::{App, Context, Window};

use super::view::AgentsView;

impl AgentsView {
    /// The pane (composer in insert mode, else the thread) takes the keys unless another
    /// column holds them.
    pub(super) fn pane_focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        if self.may_take_keys(window, cx) {
            window.focus(&gpui::Focusable::focus_handle(self, cx), cx);
        }
    }

    /// The composer (insert mode) or the thread took the keys; the header's mode word follows.
    pub(super) fn set_insert(&mut self, insert: bool, cx: &mut Context<Self>) {
        self.insert = insert;
        cx.notify();
    }

    /// The header's mode word: `INSR` while the composer has the keys, as iter-864's.
    pub fn mode(&self) -> &'static str {
        if self.insert { "INSR" } else { "NORM" }
    }

    /// Nothing holds the keys, or this view does (its thread or composer).
    pub fn may_take_keys(&self, window: &Window, cx: &App) -> bool {
        let own = [
            self.thread_focus.clone(),
            self.composer.read(cx).focus_handle(),
        ];
        may_take(window.focused(cx), &own)
    }
}

/// Whether focus may move to the composer: nothing holds it, or one of the view's own does.
fn may_take<T: PartialEq>(focused: Option<T>, own: &[T]) -> bool {
    focused.is_none_or(|f| own.contains(&f))
}

impl gpui::Focusable for AgentsView {
    fn focus_handle(&self, cx: &gpui::App) -> gpui::FocusHandle {
        match self.insert {
            true => self.composer.read(cx).focus_handle(),
            false => self.thread_focus.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::may_take;

    #[test]
    fn only_from_its_own_or_nowhere() {
        // (focused, the view's own handles: thread 1, composer 2) -> moves
        let cases = [
            (None, true),
            (Some(1), true),
            (Some(2), true),
            (Some(7), false),
        ];
        for (focused, want) in cases {
            assert_eq!(may_take(focused, &[1, 2]), want, "{focused:?}");
        }
    }
}
