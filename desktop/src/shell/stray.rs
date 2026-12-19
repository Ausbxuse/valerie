//! Keys while focus sits outside the shell's drawn tree (a handle on a view not drawn): gpui
//! would hand them to no one, so the shell's chords run anyway and the focused column takes
//! the keys back.

use gpui::{App, Entity, KeyDownEvent, Keystroke};

use super::view::Shell;

impl Shell {
    /// The one place a stray key is caught: before gpui's dispatch, for every key down.
    pub fn catch_strays(shell: &Entity<Shell>, cx: &mut App) {
        let shell = shell.downgrade();
        cx.intercept_keystrokes(move |e, window, cx| {
            let Some(shell) = shell.upgrade() else {
                return;
            };
            if lone_modifier(&e.keystroke) || shell.read(cx).root.contains_focused(window, cx) {
                return;
            }
            let event = KeyDownEvent {
                keystroke: e.keystroke.clone(),
                is_held: false,
                prefer_character_input: false,
            };
            shell.update(cx, |s, cx| {
                s.settle(window, cx);
                s.key(&event, window, cx);
            });
        })
        .detach();
    }
}

/// A modifier let go on its own (gpui reports it as a keystroke): no chord.
fn lone_modifier(k: &Keystroke) -> bool {
    matches!(
        k.key.as_str(),
        "shift" | "control" | "alt" | "platform" | "function"
    )
}
