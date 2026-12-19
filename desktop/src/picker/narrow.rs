//! The go-to sheet opened already narrowed to one kind: its prefix typed (`/` files from the empty
//! window).

use gpui::Context;

use super::item::Kind;
use super::view::PickerView;

impl PickerView {
    /// The query becomes `kind`'s prefix, the caret after it.
    pub fn narrow(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.state.set_query(kind.prefix().to_string(), 1);
        cx.notify();
    }
}
