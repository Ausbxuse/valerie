//! An editor column's input besides keys: typed text and input-method preedit (shared handler in `typed`) (committed text goes to nvim as keys), and the mouse and wheel as nvim mouse input at the cell under the pointer.

use gpui::{
    Bounds, Context, Div, KeyDownEvent, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, ScrollWheelEvent, Window, prelude::*, px,
};

use super::keys::{input, text};
use super::view::EditorView;
use crate::term::input::cell_bounds;
use crate::term::keys::Input;
use crate::theme::size as sz;
use crate::typed::{Draft, Typed};

impl Typed for EditorView {
    fn draft(&mut self) -> Option<&mut dyn Draft> {
        Some(&mut self.preedit)
    }

    /// Committed text goes to nvim as keys.
    fn commit(&mut self, typed: &str, _: &mut Context<Self>) {
        self.send(&text(typed));
    }

    /// The cursor's cell: the input method puts its candidates under it.
    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>> {
        if let (Some(_), Some(caret)) = (self.notes.rich(), self.caret.seen.rect.get()) {
            return Some(caret);
        }
        let at = self.screen.cursor;
        Some(cell_bounds(
            self.origin.get(),
            at,
            self.cell_w,
            sz::EDIT_LINE(),
        ))
    }
}

/// The mouse on the grid: a press takes the keyboard and goes to nvim with its drag and
/// release (nvim's `'mouse'` decides what they do); the wheel scrolls nvim's window.
pub fn mouse(page: Div, cx: &mut Context<EditorView>) -> Div {
    page.on_mouse_down(
        MouseButton::Left,
        cx.listener(|v, ev: &MouseDownEvent, window, cx| {
            window.focus(&v.focus, cx);
            v.mouse("left", "press", &ev.modifiers, ev.position);
        }),
    )
    .on_mouse_move(cx.listener(|v, ev: &MouseMoveEvent, _, _| {
        if ev.pressed_button == Some(MouseButton::Left) {
            v.mouse("left", "drag", &ev.modifiers, ev.position);
        }
    }))
    .on_mouse_up(
        MouseButton::Left,
        cx.listener(|v, ev: &MouseUpEvent, _, _| {
            v.mouse("left", "release", &ev.modifiers, ev.position);
        }),
    )
    .on_scroll_wheel(cx.listener(|v, ev: &ScrollWheelEvent, _, _| {
        let line = px(sz::EDIT_LINE());
        v.wheel += f32::from(ev.delta.pixel_delta(line).y) / sz::EDIT_LINE();
        let lines = v.wheel.trunc() as i32;
        v.wheel -= lines as f32;
        let dir = if lines > 0 { "up" } else { "down" };
        for _ in 0..lines.unsigned_abs() {
            v.mouse("wheel", dir, &ev.modifiers, ev.position);
        }
    }))
}

impl EditorView {
    pub(super) fn on_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.down.is_some() {
            return self.down_key(ev, cx);
        }
        self.motion.key(ev.is_held);
        if self.screen.ext.message.take().is_some() {
            cx.notify();
        }
        if self.rich_key(ev, window, cx) {
            return cx.stop_propagation();
        }
        match input(&crate::term::input::key(ev)) {
            Input::Send(keys) => self.send(&keys),
            Input::Paste => {
                let text = cx.read_from_clipboard().and_then(|c| c.text());
                if let (Some(text), Some(s)) = (text, &self.session) {
                    s.paste(&text);
                }
            }
            Input::Text | Input::Ignore => return,
        }
        cx.stop_propagation();
    }

    fn mouse(&self, button: &str, action: &str, m: &Modifiers, at: Point<Pixels>) {
        let rel = at - self.origin.get();
        let col = (f32::from(rel.x) / self.cell_w).max(0.0) as usize;
        let row = (f32::from(rel.y) / sz::EDIT_LINE()).max(0.0) as usize;
        let mods: String = [(m.control, "C"), (m.alt, "A"), (m.shift, "S")]
            .iter()
            .filter(|(on, _)| *on)
            .map(|(_, k)| *k)
            .collect();
        if let Some(s) = &self.session {
            s.mouse(button, action, &mods, (row, col));
        }
    }
}
