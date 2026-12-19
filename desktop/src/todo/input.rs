//! The typed line's typing from the platform (shared handler in `typed`), into the row being
//! edited, on one line.

use gpui::{Bounds, Context, Pixels};

use super::view::TodoView;
use crate::agents::composer::Key;
use crate::typed::{Draft, Typed};

impl Typed for TodoView {
    fn draft(&mut self) -> Option<&mut dyn Draft> {
        Some(&mut self.state.edit.as_mut()?.draft)
    }

    fn commit(&mut self, text: &str, _: &mut Context<Self>) {
        if let Some(e) = self.state.edit.as_mut() {
            // One line: a pasted or committed line break is a space.
            e.draft.key(Key::Char(&text.replace(['\r', '\n'], " ")));
        }
    }

    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>> {
        self.caret.get()
    }
}
