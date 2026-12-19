//! The mouse on a terminal column: a press selects (one click by cell, two by word, three by line), the drag extends it anywhere in the window and scrolls the scrollback while the pointer is past the grid's top or bottom (faster the further out), the release copies it.

use gpui::{
    ClipboardItem, Context, DispatchPhase, Div, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, Pixels, Point, Window, canvas, prelude::*,
};

use alacritty_terminal::grid::Dimensions;

use super::copied::Copied;
use super::view::TermView;
use crate::theme::{Theme, size as sz};

/// The most rows one autoscroll frame moves.
const MAX_SPEED: i32 = 8;

/// A drag in progress, and what the last copy shows.
#[derive(Default)]
pub struct Pointer {
    dragging: bool,
    /// Where the drag's pointer last was, in window coordinates.
    at: Option<Point<Pixels>>,
    pub(super) copied: Copied,
}

/// Rows an autoscroll frame moves for a pointer `past` px beyond the grid's edge: 1 a few px
/// out, one more per two rows further, at most [`MAX_SPEED`].
pub fn speed(past: f32, lh: f32) -> i32 {
    if past.is_nan() || past <= 0.0 {
        return 0;
    }
    ((1.0 + past / (2.0 * lh)).floor() as i32).min(MAX_SPEED)
}

/// Rows to scroll into the scrollback this frame for a pointer at `y` over a grid from `top`
/// to `bottom`: positive above the top (older rows), negative below the bottom, 0 inside.
pub fn rows_up(y: f32, top: f32, bottom: f32, lh: f32) -> i32 {
    if y < top {
        speed(top - y, lh)
    } else if y > bottom {
        -speed(y - bottom, lh)
    } else {
        0
    }
}

/// What a press with `clicks` clicks selects by.
pub fn unit(clicks: usize) -> alacritty_terminal::selection::SelectionType {
    use alacritty_terminal::selection::SelectionType as T;
    match clicks {
        0 | 1 => T::Simple,
        2 => T::Semantic,
        _ => T::Lines,
    }
}

/// The column's mouse: the press on `page`; while a drag lasts, moves and the release anywhere
/// in the window, and an autoscroll step each frame the pointer stays past the grid.
pub fn mouse(page: Div, v: &TermView, theme: &Theme, cx: &mut Context<TermView>) -> Div {
    let view = cx.entity();
    let dragging = v.pointer.dragging;
    let drag = canvas(
        |_, _, _| {},
        move |_, _, window, cx| {
            if dragging {
                listen(&view, window, cx);
            }
        },
    )
    .absolute()
    .size_full();
    let copied = v.pointer.copied.layers(v.cell_w, theme);
    page.on_mouse_down(
        MouseButton::Left,
        cx.listener(|v, ev: &MouseDownEvent, window, cx| {
            window.focus(&v.focus, cx);
            let (row, col, right) = v.cell_at(ev.position);
            v.screen.select_from(row, col, right, unit(ev.click_count));
            v.pointer.dragging = true;
            v.pointer.at = Some(ev.position);
            cx.notify();
        }),
    )
    .child(drag)
    .children(copied)
}

/// This frame's window-wide drag listeners, and the autoscroll step when the pointer is out.
fn listen(view: &gpui::Entity<TermView>, window: &mut Window, cx: &mut gpui::App) {
    let v = view.clone();
    window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble {
            v.update(cx, |v, cx| v.drag_to(ev.position, cx));
        }
    });
    let v = view.clone();
    window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
            v.update(cx, |v, cx| v.release(cx));
        }
    });
    let v = view.clone();
    cx.defer(move |cx| v.update(cx, |v, cx| v.autoscroll(cx)));
}

impl TermView {
    /// The view cell under a window position: (row, column, on its right half).
    pub(super) fn cell_at(&self, at: Point<Pixels>) -> (usize, usize, bool) {
        let rel = at - self.origin.get();
        let x = (f32::from(rel.x) / self.cell_w).max(0.0);
        let y = (f32::from(rel.y) / sz::TERM_LINE).max(0.0);
        (y as usize, x as usize, x.fract() > 0.5)
    }

    /// The wheel to a program that asked for mouse reports, at the pointer's cell; false when
    /// it didn't.
    pub(super) fn report_wheel(
        &mut self,
        lines: i32,
        at: Point<Pixels>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(sgr) = self.screen.mouse_reports() else {
            return false;
        };
        let (row, col, _) = self.cell_at(at);
        let cols = self.screen.term.columns();
        let cell = (
            col.min(cols.saturating_sub(1)),
            row.min(self.screen.rows().saturating_sub(1)),
        );
        let n = lines.unsigned_abs() as usize;
        let report = super::keys::wheel_report(lines > 0, n, cell, sgr);
        let outs = self.session.commands(report);
        self.apply(outs, cx);
        true
    }

    fn drag_to(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if !self.pointer.dragging {
            return;
        }
        self.pointer.at = Some(at);
        let (row, col, right) = self.cell_at(at);
        self.screen.select_to(row, col, right);
        cx.notify();
    }

    /// The pointer is past the grid's top or bottom: the scrollback moves and the selection
    /// follows to the edge row; the next frame steps again.
    fn autoscroll(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.pointer.at.filter(|_| self.pointer.dragging) else {
            return;
        };
        let top = f32::from(self.origin.get().y);
        let rows = self.screen.rows();
        let bottom = top + rows as f32 * sz::TERM_LINE;
        let n = rows_up(f32::from(at.y), top, bottom, sz::TERM_LINE);
        if n == 0 || !self.screen.scroll_moves(n) {
            return;
        }
        let (_, col, right) = self.cell_at(at);
        let row = if n > 0 { 0 } else { rows.saturating_sub(1) };
        self.screen.select_to(row, col, right);
        cx.notify();
    }

    /// The release copies the selection (clipboard and primary) and shows it; a click without
    /// a drag clears it.
    fn release(&mut self, cx: &mut Context<Self>) {
        self.pointer.dragging = false;
        self.pointer.at = None;
        match self.screen.selected() {
            Some(text) => {
                let spans = self.screen.selected_spans();
                self.pointer.copied.show(&text, spans);
                crate::clip::write(ClipboardItem::new_string(text.clone()), cx);
                cx.write_to_primary(ClipboardItem::new_string(text));
            }
            None => self.screen.clear_selection(),
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{rows_up, speed};

    #[test]
    fn autoscroll_speed_grows_with_the_overshoot() {
        let table = [
            (0.0, 0),
            (-3.0, 0),
            (1.0, 1),
            (29.0, 1),
            (30.0, 2),
            (75.0, 3),
            (900.0, 8),
        ];
        for (past, want) in table {
            assert_eq!(speed(past, 15.0), want, "{past}");
        }
        assert_eq!(speed(f32::NAN, 15.0), 0);
    }

    #[test]
    fn above_scrolls_up_below_down_inside_not() {
        let table = [
            (50.0, 2),
            (100.0, 0),
            (400.0, 0),
            (420.0, -1),
            (450.0, -2),
            (0.0, 4),
        ];
        for (y, want) in table {
            assert_eq!(rows_up(y, 100.0, 400.0, 15.0), want, "{y}");
        }
    }
}
