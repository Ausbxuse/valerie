//! The platform's typing into any view, once: committed text and the input method's preedit
//! reach a view through `Typed`, which gpui's input handler is built on for every text input.
//!
//! gpui hands printable keys and IME commits to `replace_text_in_range`, the preedit to
//! `replace_and_mark_text_in_range`, and asks `bounds_for_range` where the candidate window
//! goes. Its Linux backend asks for nothing else, so there is no document model here.

use std::ops::Range;

use gpui::{
    App, Bounds, Context, Entity, FocusHandle, InputHandler, Pixels, Point, Subscription,
    UTF16Selection, Window,
};

use crate::agents::composer::Composer;

/// Where the input method's uncommitted text lives while it is composed.
pub trait Draft {
    fn preedit(&self) -> &str;
    fn set_preedit(&mut self, text: &str);
    /// Drops the preedit; true if there was one.
    fn cancel_preedit(&mut self) -> bool;
}

impl Draft for Composer {
    fn preedit(&self) -> &str {
        Composer::preedit(self)
    }
    fn set_preedit(&mut self, text: &str) {
        Composer::set_preedit(self, text);
    }
    fn cancel_preedit(&mut self) -> bool {
        Composer::cancel_preedit(self)
    }
}

/// A bare preedit, for views that pass committed text straight on (terminal, editor).
impl Draft for String {
    fn preedit(&self) -> &str {
        self
    }
    fn set_preedit(&mut self, text: &str) {
        text.clone_into(self);
    }
    fn cancel_preedit(&mut self) -> bool {
        !std::mem::take(self).is_empty()
    }
}

/// A view that takes typing.
pub trait Typed: 'static + Sized {
    /// What takes typing now, holding the preedit; `None`: the view takes no text now.
    fn draft(&mut self) -> Option<&mut dyn Draft>;
    /// Committed text (a key, an input-method commit); the preedit is already dropped.
    fn commit(&mut self, text: &str, cx: &mut Context<Self>);
    /// Where the input method puts its candidates, in window coordinates (`None`: the input).
    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>>;
}

/// A typed view's focus watch: redrawn when it gains focus; its preedit dropped and redrawn when
/// it loses it.
pub fn focus_redraws<V: Typed>(
    focus: &FocusHandle,
    window: &mut Window,
    cx: &mut Context<V>,
) -> [Subscription; 2] {
    [
        cx.on_focus(focus, window, |_, _, cx| cx.notify()),
        cx.on_blur(focus, window, |v, _, cx| {
            if let Some(d) = v.draft() {
                d.cancel_preedit();
            }
            cx.notify();
        }),
    ]
}

/// gpui's input handler for a `Typed` view, made during the paint of its input layer.
pub struct Handler<V> {
    view: Entity<V>,
    bounds: Bounds<Pixels>,
}

impl<V: Typed> Handler<V> {
    pub fn new(view: Entity<V>, bounds: Bounds<Pixels>) -> Self {
        Handler { view, bounds }
    }
}

impl<V: Typed> InputHandler for Handler<V> {
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut App,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: 0..0,
            reversed: false,
        })
    }

    fn marked_text_range(&mut self, _: &mut Window, cx: &mut App) -> Option<Range<usize>> {
        self.view.update(cx, |v, _| {
            let n = v.draft()?.preedit().encode_utf16().count();
            (n > 0).then_some(0..n)
        })
    }

    fn text_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<String> {
        None
    }

    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut App,
    ) {
        crate::keys::log::note(|| format!("  input method commit {text:?}"));
        self.view.update(cx, |v, cx| {
            let Some(d) = v.draft() else { return };
            d.cancel_preedit();
            v.commit(text, cx);
            cx.notify();
        });
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut App,
    ) {
        crate::keys::log::note(|| format!("  input method preedit {text:?}"));
        self.view.update(cx, |v, cx| {
            if let Some(d) = v.draft() {
                d.set_preedit(text);
                cx.notify();
            }
        });
    }

    fn unmark_text(&mut self, _: &mut Window, cx: &mut App) {
        self.view.update(cx, |v, cx| {
            if v.draft().is_some_and(|d| d.cancel_preedit()) {
                cx.notify();
            }
        });
    }

    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: &mut Window,
        cx: &mut App,
    ) -> Option<Bounds<Pixels>> {
        let at = self.view.update(cx, |v, _| v.ime_bounds());
        Some(at.unwrap_or(self.bounds))
    }

    fn character_index_for_point(
        &mut self,
        _: Point<Pixels>,
        _: &mut Window,
        _: &mut App,
    ) -> Option<usize> {
        None
    }

    fn accepts_text_input(&mut self, _: &mut Window, cx: &mut App) -> bool {
        self.view.update(cx, |v, _| v.draft().is_some())
    }
}
