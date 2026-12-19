//! Super-.'s pick typed where the keyboard was (iter-864's emoji target): once the column has the keyboard back (the next frame, its input handler set again) the emoji goes in as typed text, through every column's own typing path; where nothing takes text it is copied.

use gpui::{ClipboardItem, Context, Keystroke, Modifiers, Window};

use super::view::Shell;

impl Shell {
    pub(super) fn type_emoji(&mut self, text: String, window: &mut Window, _: &mut Context<Self>) {
        window.on_next_frame(move |window, cx| {
            let key = Keystroke {
                modifiers: Modifiers::default(),
                key: String::new(),
                key_char: Some(text.clone()),
            };
            if !window.dispatch_keystroke(key, cx) {
                crate::clip::write(ClipboardItem::new_string(text), cx);
            }
        });
    }
}
