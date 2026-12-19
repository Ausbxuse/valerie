//! The new-task sheet's typing from the platform (shared handler in `typed`), into the project
//! query or the prompt, whichever field is focused.

use gpui::{Bounds, Context, Pixels};

use super::view::NewTaskView;
use crate::typed::{Draft, Typed};

impl Typed for NewTaskView {
    fn draft(&mut self) -> Option<&mut dyn Draft> {
        Some(self.form.draft()?)
    }

    fn commit(&mut self, text: &str, _: &mut Context<Self>) {
        self.form.type_text(text);
        self.note = None;
    }

    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>> {
        self.caret.get()
    }
}
