//! The composer's typing from the platform (shared handler in `typed`): text and the input
//! method's preedit go into the draft while a conversation is the target.

use gpui::{Bounds, Context, Pixels};

use super::composer::Key;
use super::composer_view::ComposerView;
use crate::typed::{Draft, Typed};

impl Typed for ComposerView {
    fn draft(&mut self) -> Option<&mut dyn Draft> {
        if self.enabled() {
            Some(&mut self.composer)
        } else {
            None
        }
    }

    fn commit(&mut self, text: &str, _: &mut Context<Self>) {
        self.composer.key(Key::Char(text));
    }

    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>> {
        self.caret.get()
    }
}
