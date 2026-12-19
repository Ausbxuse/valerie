//! Where the minimap's pill goes on the system bar and how wide it is: centred between the host
//! tabs and the status corner, slid left when the corner needs the room, its blocks squeezed
//! (iter-864's `chip_x`, `minimap_w`, `squeeze`) before its name is cut.

use super::Block;
use crate::status::fit::{CLEAR, room};
use crate::theme::size;

/// The pill's left on a bar `bar_w` wide (iter-864 `chip_x` over `tab_room`): centred on the
/// bar, slid left to stay `CLEAR` short of the status corner, never into the host tabs.
pub fn pill_x(bar_w: f32, pill: f32, tabs: f32, corner: f32) -> f32 {
    let side = size::BAR_SIDE();
    let (left, right) = (side + tabs + CLEAR, bar_w - side - corner - CLEAR);
    ((bar_w - pill) / 2.0).round().min(right - pill).max(left)
}

/// The pill's width (iter-864's `minimap_w`): its padding, the name `name_w` wide, the hairline
/// and the blocks `blocks_w` wide.
pub fn pill_w(name_w: f32, blocks_w: f32) -> f32 {
    let (pad, gap) = (size::MINI_PAD(), size::MINI_PILL_GAP());
    2.0 * pad + size::MINI_NAME_PAD() + name_w + 2.0 * gap + 1.0 + blocks_w
}

/// The narrowest block (a narrow bar squeezes them to it), the gap between two.
fn least_block() -> f32 {
    (size::cp(size::MINI_MIN_W) * 2.0).round() / 2.0
}
fn gap() -> f32 {
    size::cp(size::MINI_GAP)
}

/// `n` blocks at their narrowest.
pub fn least(n: usize) -> f32 {
    n as f32 * least_block() + n.saturating_sub(1) as f32 * gap()
}

/// The blocks' width.
pub fn row_w(row: &[Block]) -> f32 {
    row.last().map_or(0.0, |b| b.x + b.w)
}

/// Blocks wider than `room` narrowed in proportion, the gaps kept, none under the narrowest
/// (iter-864's `squeeze`, before the corner drops anything).
pub fn squeeze(row: &mut [Block], room: f32) {
    let w = row_w(row);
    let sum: f32 = row.iter().map(|b| b.w).sum();
    if w <= room || sum <= 0.0 {
        return;
    }
    let f = ((room - (w - sum)) / sum).clamp(0.0, 1.0);
    let mut x = 0.0;
    for b in row.iter_mut() {
        b.x = x;
        b.w = (b.w * f).floor().max(least_block());
        x += b.w + gap();
    }
}

/// The pill on a bar `bar_w` wide beside the tabs and the corner `(tabs, corner)` wide: its
/// blocks squeezed to the room left (`row`), then its left and, when its name must be cut (even
/// the narrowest blocks don't fit it whole), the most it may take: to `CLEAR` short of the
/// corner; none when even no name fits.
pub fn place(
    bar_w: f32,
    (tabs, corner): (f32, f32),
    name_w: f32,
    row: &mut [Block],
) -> Option<(f32, Option<f32>)> {
    let room = room(bar_w, tabs, corner);
    squeeze(row, room - pill_w(name_w, 0.0));
    let w = pill_w(name_w, row_w(row));
    let x = pill_x(bar_w, w.min(room), tabs, corner);
    let right = bar_w - size::BAR_SIDE() - corner - CLEAR;
    let cut = (w > room).then_some(right - x);
    (room >= pill_w(0.0, row_w(row))).then_some((x, cut))
}

#[cfg(test)]
mod tests {
    use super::super::blocks;
    use super::*;
    use crate::shell::strip::Placed;

    fn at(id: u64, x: f32, w: f32) -> Placed {
        Placed {
            id,
            x,
            w,
            y: [0.0, 1.0],
        }
    }

    #[test]
    fn the_pill_is_centred_unless_the_corner_needs_the_room() {
        let side = size::BAR_SIDE();
        assert_eq!(pill_x(1400.0, 200.0, 100.0, 300.0), 600.0, "centred");
        let x = pill_x(1400.0, 200.0, 100.0, 700.0);
        assert_eq!(
            x,
            1400.0 - side - 700.0 - CLEAR - 200.0,
            "slid left of the corner"
        );
        let x = pill_x(1400.0, 200.0, 500.0, 900.0);
        assert_eq!(x, side + 500.0 + CLEAR, "never into the tabs");
        let room = room(640.0, 190.0, 300.0);
        let x = pill_x(640.0, room, 190.0, 300.0);
        assert_eq!(x + room, 640.0 - side - 300.0 - CLEAR, "cut to the gap");
    }

    /// iter-864's squeeze: untouched when it fits; else in proportion, the gaps kept, never under
    /// the narrowest block.
    #[test]
    fn a_narrow_bar_squeezes_the_blocks() {
        let placed = [at(0, 0.0, 1300.0), at(1, 1310.0, 600.0)];
        let mut b = blocks(&placed, 2000.0, 800.0, 0);
        let before = b.clone();
        squeeze(&mut b, 100.0);
        assert_eq!(b, before, "fits: untouched");
        squeeze(&mut b, 40.0);
        assert!(row_w(&b) <= 40.0, "{}", row_w(&b));
        assert!(b[0].w > b[1].w, "still in proportion");
        assert_eq!(b[1].x, b[0].x + b[0].w + gap(), "the gap stays");
        let many: Vec<Placed> = (0..12).map(|i| at(i, i as f32 * 900.0, 880.0)).collect();
        let mut many = blocks(&many, 2000.0, 800.0, 0);
        squeeze(&mut many, 30.0);
        assert!(
            many.iter().all(|b| b.w == least_block()),
            "no narrower than 14 mockup px"
        );
        assert!((row_w(&many) - least(12)).abs() < 1e-3);
    }
}
