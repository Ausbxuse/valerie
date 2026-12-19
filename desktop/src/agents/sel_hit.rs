//! Where the mouse is over the thread's texts: the unit and byte under a point, each text where
//! it was painted, moved as far as its row moved since (a row kept as last drawn paints no
//! marks, `prose_text::row_mark`).

use gpui::{Pixels, Point, point, px};

use super::mouse_sel::Pos;
use super::prose_text::Hit;
use super::view::AgentsView;

/// A point as logical px.
pub(super) fn xy(p: Point<Pixels>) -> (f32, f32) {
    (f32::from(p.x), f32::from(p.y))
}

/// The unit under `p` (`exact`: only inside one; else the nearest) and the byte
/// under it (`nearest`: the boundary closest to `p`, where a drag starts and ends). `now`: where
/// a row is now, if it shows; a text is where it was painted, moved as far as its row moved
/// since (a row kept as last drawn paints no marks).
pub(crate) fn hit(
    hits: &[Hit],
    p: Point<Pixels>,
    (exact, nearest): (bool, bool),
    now: impl Fn(usize) -> Option<Point<Pixels>>,
) -> Option<Pos> {
    // `p` where it was over each shown text as that was painted
    let shown = hits
        .iter()
        .filter_map(|h| Some((h, p - (now(h.row)? - h.origin))));
    let dist = |(h, p): &(&Hit, Point<Pixels>)| {
        let (x, y) = xy(*p);
        let b = h.layout.bounds();
        let (x0, y0) = xy(b.origin);
        let (x1, y1) = (x0 + f32::from(b.size.width), y0 + f32::from(b.size.height));
        let dy = (y0 - y).max(y - y1 + 0.01).max(0.0);
        let dx = (x0 - x).max(x - x1).max(0.0);
        (dy, dx)
    };
    let (h, p) = match exact {
        true => shown.clone().find(|(h, p)| h.layout.bounds().contains(p))?,
        false => shown.min_by(|a, b| {
            dist(a)
                .partial_cmp(&dist(b))
                .unwrap_or(std::cmp::Ordering::Equal)
        })?,
    };
    let off = h.layout.index(p, nearest);
    Some(Pos {
        row: h.row,
        unit: h.unit,
        off: h.base + off,
    })
}

impl AgentsView {
    /// Row `row`'s top left as the thread shows it now (under the list's top gap, where its
    /// mark is painted), while it shows.
    pub(super) fn row_now(&self, row: usize) -> Option<Point<Pixels>> {
        let b = self
            .list
            .bounds_for_item(row)
            .filter(|_| row < self.rows.len())?;
        let view = self.list.viewport_bounds();
        let gap = point(px(0.0), px(crate::theme::size::THREAD_TOP()));
        (b.bottom() > view.top() && b.top() < view.bottom()).then(|| b.origin + gap)
    }
}
