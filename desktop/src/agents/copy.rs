//! Copy buttons: a click puts the text on the clipboard and the button shows a check for two
//! seconds. `Copied` remembers which button that is, shared by every row.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui::{App, ClipboardItem, Div, SharedString, Stateful, div, prelude::*, px};

use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::COPY_ICON;

const HOLD: Duration = Duration::from_secs(2);

/// The id of the button just clicked, while it shows its check.
#[derive(Clone, Default)]
pub struct Copied(Rc<RefCell<Option<SharedString>>>);

impl Copied {
    /// The id of the button showing its check, if one does.
    pub fn shown(&self) -> Option<SharedString> {
        self.0.borrow().clone()
    }

    /// Whether the button `id` shows its check.
    pub fn shows(&self, id: &str) -> bool {
        self.0.borrow().as_ref().is_some_and(|s| s.as_ref() == id)
    }

    fn set(&self, id: SharedString, text: &str, cx: &mut App) {
        crate::clip::write(ClipboardItem::new_string(text.to_owned()), cx);
        *self.0.borrow_mut() = Some(id.clone());
        cx.refresh_windows();
        let this = self.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(HOLD).await;
            if this.shows(&id) {
                *this.0.borrow_mut() = None;
                cx.update(|cx| cx.refresh_windows());
            }
        })
        .detach();
    }
}

/// A round button `size` across holding the copy icon (a check once clicked); hover fill.
pub fn button(
    id: impl Into<SharedString>,
    text: String,
    size: f32,
    copied: &Copied,
    theme: &Theme,
) -> Stateful<Div> {
    let id: SharedString = id.into();
    let done = copied.shows(&id);
    let (copied, key) = (copied.clone(), id.clone());
    round(id, if done { "check" } else { "copy" }, size, theme)
        .on_click(move |_, _, cx| copied.set(key.clone(), &text, cx))
}

/// A round button `size` across holding `glyph`, filled on hover: the copy and run buttons.
pub fn round(id: SharedString, glyph: &'static str, size: f32, theme: &Theme) -> Stateful<Div> {
    let hover = theme.hover;
    div()
        .id(id)
        .flex_none()
        .size(px(size))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(icon(glyph).size(px(COPY_ICON())).text_color(theme.text_2))
}
