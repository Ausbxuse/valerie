//! Neovide's smooth scrolling of the grid (iter-864's gridview `SmoothScroll`): when nvim scrolls a window (its `win_viewport` scroll delta: Ctrl-d, G, a search, the wheel) its rows glide from where they were to their new place in 150 ms, the rows that just left drawn while they slide out (kept by an index that follows the text); a jump farther than the window glides only its last `FAR_LINES` rows. No gpui.

use std::collections::{BTreeMap, HashMap};

use rmpv::Value;

use super::grid::{Cell, Grid};
use super::redraw::{Screen, u};
use crate::motion::{Spring, omega_for_settle};

/// A far jump (`G` in a long file) glides this many rows (Neovide's
/// `scroll_animation_far_lines`, with more rows so the glide reads).
pub const FAR_LINES: i64 = 4;
/// iter-864's SCROLL_OMEGA: a scroll settles in 150 ms.
const OMEGA: f32 = omega_for_settle(0.150);

/// The rows `top..bot` and columns `left..right` of the screen that glide.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Region {
    pub top: usize,
    pub bot: usize,
    pub left: usize,
    pub right: usize,
}

/// The rows each window's view moved down its buffer since the last flush, by grid.
#[derive(Clone, Debug, Default)]
pub struct Deltas(BTreeMap<u64, i64>);

impl Deltas {
    /// `win_viewport [grid, win, topline, botline, curline, curcol, line_count, scroll_delta]`.
    pub fn viewport(&mut self, a: &[Value]) {
        let d = a.get(7).and_then(Value::as_i64).unwrap_or(0);
        if d != 0 {
            *self.0.entry(u(a, 0) as u64).or_default() += d;
        }
    }
}

impl Screen {
    /// The window that scrolled in this flush (the cursor's first) as a screen region, and by
    /// how many rows; the deltas are taken.
    pub fn scrolled(&mut self) -> Option<(Region, i64)> {
        let deltas = std::mem::take(&mut self.deltas.0);
        let mut moved: Vec<(u64, i64)> = deltas.into_iter().collect();
        moved.sort_by_key(|(g, _)| *g != self.wins.cursor.0);
        moved.into_iter().find_map(|(g, rows)| {
            let p = self.wins.places.get(&g)?;
            let top = usize::try_from(p.row).ok()?;
            let left = usize::try_from(p.col).ok()?;
            let flat = p.float.is_none() && !p.hidden && p.height > 0;
            let (bot, right) = (top + p.height, left + p.width);
            flat.then_some((
                Region {
                    top,
                    bot,
                    left,
                    right,
                },
                rows,
            ))
        })
    }
}

/// The glide of one region: its rows by an index that follows the text (a scroll up by `n`
/// adds `n` to `total`, so a line keeps its key), and how far they are drawn below their place.
pub struct Slide {
    offset: Spring,
    region: Option<Region>,
    total: i64,
    lines: HashMap<i64, Vec<Cell>>,
}

impl Default for Slide {
    fn default() -> Self {
        Slide {
            offset: Spring::new(0.0, OMEGA).with_precision(0.25),
            region: None,
            total: 0,
            lines: HashMap::new(),
        }
    }
}

/// What the region draws this frame: each row's place (a screen row, fractional) and cells.
pub struct SlideView<'a> {
    pub region: Region,
    pub rows: Vec<(f32, &'a [Cell])>,
}

impl Slide {
    pub fn moving(&self) -> bool {
        self.offset.moving()
    }

    /// The px the region's rows are drawn below their place now.
    pub fn offset(&self) -> f32 {
        self.offset.pos()
    }

    /// The region while it glides.
    pub fn region(&self) -> Option<Region> {
        self.region.filter(|_| self.moving())
    }

    /// Moves `dt` seconds on; true while it still glides (forgets its rows once it rests).
    pub fn step(&mut self, dt: f32) -> bool {
        let moving = self.offset.step(dt);
        if !moving {
            *self = Slide::default();
        }
        moving
    }

    fn store(&mut self, g: &Grid, reg: Region) {
        for r in reg.top..reg.bot.min(g.height) {
            let row = g.row(r);
            let (l, rt) = (reg.left.min(row.len()), reg.right.min(row.len()));
            let key = (r - reg.top) as i64 + self.total;
            self.lines.insert(key, row[l..rt].to_vec());
        }
    }

    /// One flush: the screen as drawn before it (`was`), as it is now, and the region that
    /// scrolled by `rows`; the px its text moved up (to carry the cursor along), if it did.
    pub fn flush(
        &mut self,
        (was, now): (&Grid, &Grid),
        scrolled: Option<(Region, i64)>,
        line_h: f32,
    ) -> Option<f32> {
        if (was.width, was.height) != (now.width, now.height) {
            *self = Slide::default();
            return None;
        }
        let Some((reg, n)) = scrolled.filter(|s| s.1 != 0) else {
            // the text changed under a glide still running
            if let Some(reg) = self.region() {
                self.store(now, reg);
            }
            return None;
        };
        if self.region() != Some(reg) {
            *self = Slide::default();
            self.region = Some(reg);
        }
        self.store(was, reg);
        let h = (reg.bot - reg.top) as i64;
        // nothing between the old screen and the new is known on a far jump: the old screen
        // is keyed right above (or below) the new one and only its last rows glide
        let (keys, n) = match n.abs() >= h {
            true => (n.signum() * h, n.signum() * FAR_LINES.min(h)),
            false => (n, n),
        };
        self.total += keys;
        self.store(now, reg);
        let most = h as f32 * line_h;
        let off = (self.offset.pos() + n as f32 * line_h).clamp(-most, most);
        self.offset.shift(off - self.offset.pos());
        self.offset.retarget(0.0);
        let total = self.total;
        let near = (total - 2 * h)..(total + 3 * h);
        self.lines.retain(|k, _| near.contains(k));
        Some(n as f32 * line_h)
    }

    /// The rows to draw while it glides, the offset on whole device px (`scale` a px) so the
    /// text doesn't shimmer.
    pub fn view(&self, line_h: f32, scale: f32) -> Option<SlideView<'_>> {
        let region = self.region()?;
        let offset = (self.offset() * scale.max(1.0)).round() / scale.max(1.0);
        let h = (region.bot - region.top) as i64;
        let shift = (offset / line_h).ceil() as i64 + 1;
        let keys = (self.total - shift.max(0) - 1)..(self.total + h + (-shift).max(0) + 2);
        let rows = keys
            .filter_map(|k| {
                let cells = self.lines.get(&k)?;
                let at = region.top as f32 + (k - self.total) as f32 + offset / line_h;
                let seen = at > region.top as f32 - 1.0 && at < region.bot as f32;
                seen.then_some((at, cells.as_slice()))
            })
            .collect();
        Some(SlideView { region, rows })
    }
}

#[cfg(test)]
#[path = "scroll_glide_tests.rs"]
mod tests;
