//! A terminal column's input besides key bindings: typed text and input-method preedit (shared handler in `typed`). Also the grid helpers the editor shares: a keystroke as a `Key`, a cell's bounds.

use gpui::{Bounds, Context, KeyDownEvent, Pixels, Point, point, px, size};

use super::keys::{Key, Mods, text_lines};
use super::view::TermView;
use crate::theme::size as sz;
use crate::typed::{Draft, Typed};

impl Typed for TermView {
    fn draft(&mut self) -> Option<&mut dyn Draft> {
        Some(&mut self.preedit)
    }

    fn commit(&mut self, text: &str, cx: &mut Context<Self>) {
        self.type_lines(text_lines(text), cx);
    }

    /// The cursor's cell: the input method puts its candidates under it.
    fn ime_bounds(&mut self) -> Option<Bounds<Pixels>> {
        let at = self.screen.term.grid().cursor.point;
        let row = at.line.0.max(0) as usize;
        Some(cell_bounds(
            self.origin.get(),
            (row, at.column.0),
            self.cell_w,
            sz::TERM_LINE,
        ))
    }
}

/// The grid cell at (row, column) under a grid drawn from `origin`, in window coordinates.
pub fn cell_bounds(
    origin: Point<Pixels>,
    (row, col): (usize, usize),
    cw: f32,
    lh: f32,
) -> Bounds<Pixels> {
    let at = point(px(col as f32 * cw), px(row as f32 * lh));
    Bounds::new(origin + at, size(px(cw), px(lh)))
}

/// A keystroke as the grid columns' key tables take it.
pub fn key(ev: &KeyDownEvent) -> Key {
    let k = &ev.keystroke;
    let m = &k.modifiers;
    Key {
        key: k.key.clone(),
        mods: Mods {
            ctrl: m.control,
            alt: m.alt,
            shift: m.shift,
            platform: m.platform,
        },
        text: k.key_char.clone(),
    }
}
