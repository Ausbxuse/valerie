//! The scrollback's pixel-smooth offset (iter-864's `scroll_rows`): wheel and touchpad pixels move the view by whole lines (the emulator's display offset) plus a remainder drawn as a part row above the first, so a touchpad follows the fingers 1:1.

use super::bell::Emu;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line};
use alacritty_terminal::term::cell::Flags;

use super::glyph::glyph;
use super::paint::Frame;
use super::palette::Palette;
use crate::theme::size as sz;

/// Moves a view `offset` whole lines and `frac` px up from the live screen by `dpx` px (up is
/// positive), with `history` lines above it and rows `lh` px tall: the new (offset, frac), the
/// remainder in `[0, lh)` and 0 at either end.
pub fn glide(offset: usize, frac: f32, history: usize, dpx: f32, lh: f32) -> (usize, f32) {
    let max = history as f32 * lh;
    let total = (offset as f32 * lh + frac + dpx).clamp(0.0, max);
    let lines = (total / lh).floor();
    let rest = total - lines * lh;
    let lines = lines as usize;
    if lines >= history || rest < 0.01 {
        (lines.min(history), 0.0)
    } else {
        (lines, rest)
    }
}

/// The remainder snapped to device pixels, so rows never land between them.
pub fn snapped(frac: f32, scale: f32) -> f32 {
    let scale = if scale > 0.0 { scale } else { 1.0 };
    (frac * scale).round() / scale
}

impl Frame {
    /// The view `frac` px above its top line (smooth scrollback): the line above drawn as a
    /// part row over the first, every row `frac` px lower, the last clipped.
    pub fn with_lead(mut self, term: &Emu, pal: &Palette, frac: f32) -> Frame {
        let grid = term.grid();
        let above = -(grid.display_offset() as i32) - 1;
        if frac <= 0.0 || -above as usize > grid.history_size() {
            return self;
        }
        let spacer = Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER;
        let cells = &grid[Line(above)];
        let row = (0..grid.columns())
            .map(|c| &cells[Column(c)])
            .map(|cell| (!cell.flags.intersects(spacer)).then(|| glyph(cell, pal, false)))
            .collect();
        self.rows.insert(0, row);
        self.cursor = self.cursor.map(|(r, c, s)| (r + 1, c, s));
        self.shift = frac - sz::TERM_LINE;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pixels_become_lines_and_a_remainder() {
        let lh = 15.0;
        let cases = [
            // (offset, frac, history, dpx) -> (offset, frac)
            ((0, 0.0, 100, 7.0), (0, 7.0)),
            ((0, 7.0, 100, 10.0), (1, 2.0)),
            ((1, 2.0, 100, -2.0), (1, 0.0)),
            ((1, 0.0, 100, -20.0), (0, 0.0)),
            ((0, 0.0, 100, 45.0), (3, 0.0)),
            ((99, 10.0, 100, 30.0), (100, 0.0)),
            ((0, 0.0, 0, 30.0), (0, 0.0)),
        ];
        for ((o, f, h, d), want) in cases {
            assert_eq!(glide(o, f, h, d, lh), want, "{o} {f} {h} {d}");
        }
    }

    #[test]
    fn remainders_snap_to_device_pixels() {
        assert_eq!(snapped(7.3, 1.0), 7.0);
        assert_eq!(snapped(7.3, 2.0), 7.5);
        assert_eq!(snapped(7.3, 0.0), 7.0);
    }
}
