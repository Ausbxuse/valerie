//! `Alt-Shift-a` asks first: a card centred over the whole window, "Close window nixc?", until y or
//! Enter closes the window or any other key keeps it. A window whose agent works isn't closed:
//! the card says so and any key dismisses it.

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent, SharedString, Window,
    div, prelude::*, px,
};

use crate::picker::sheet::surface;
use crate::theme::{Theme, size};

pub enum Answer {
    Close,
    Keep,
}

/// What a key answers: y or Enter (no modifiers) closes; a modifier alone or `Alt-Shift-a` again
/// (a key repeat) waits; anything else keeps, the key taken (iter-864's closeask: every key is the
/// question's). A working window only keeps.
pub fn answer(key: &str, again: bool, plain: bool, working: bool) -> Option<bool> {
    if again
        || matches!(
            key,
            "shift" | "control" | "alt" | "super" | "platform" | "function"
        )
    {
        return None;
    }
    Some(!working && plain && matches!(key, "y" | "enter"))
}

pub struct CloseAsk {
    name: SharedString,
    working: bool,
    focus: FocusHandle,
}

impl EventEmitter<Answer> for CloseAsk {}

impl CloseAsk {
    pub fn new(name: String, working: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        CloseAsk {
            name: name.into(),
            working,
            focus,
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let m = &ev.keystroke.modifiers;
        let plain = !(m.control || m.platform || m.shift || m.function);
        let again = m.alt && m.shift && ev.keystroke.key == "a";
        let Some(close) = answer(&ev.keystroke.key, again, plain, self.working) else {
            return;
        };
        cx.stop_propagation();
        cx.emit(if close { Answer::Close } else { Answer::Keep });
    }
}

impl Focusable for CloseAsk {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for CloseAsk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let (title, detail) = if self.working {
            (
                format!("{} is working", self.name),
                "Its window stays open.",
            )
        } else {
            (format!("Close window {}?", self.name), "Its columns close.")
        };
        let card = surface(&t)
            .w(px(size::ASK_W()))
            .p(px(size::ASK_PAD()))
            .gap(px(size::ASK_GAP()))
            .child(
                div()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(t.status().warn)
                    .child(title),
            )
            .child(div().text_color(t.text_2).child(detail));
        div()
            .id("close-ask")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(card)
    }
}

#[cfg(test)]
mod tests {
    use super::answer;

    #[test]
    fn y_or_enter_closes_anything_else_keeps() {
        for (key, alt, plain, working, want) in [
            ("y", false, true, false, Some(true)),
            ("enter", false, true, false, Some(true)),
            ("enter", false, false, false, Some(false)),
            ("n", false, true, false, Some(false)),
            ("escape", false, true, false, Some(false)),
            ("enter", false, true, true, Some(false)),
            ("shift", false, false, false, None),
            ("a", true, false, false, None),
            ("o", false, false, false, Some(false)),
        ] {
            assert_eq!(
                answer(key, alt, plain, working),
                want,
                "{key} {alt} {working}"
            );
        }
    }
}
