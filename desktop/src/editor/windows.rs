//! nvim's windows under `ext_multigrid` (no gpui): each window's own grid, where nvim places it (`win_pos`, `win_float_pos`, hidden, closed), and the screen composed from them: grid 1 underneath (window separators), the splits, then the floats in nvim's `compindex` order.

use std::collections::BTreeMap;

use rmpv::Value;

use super::grid::{Cell, Grid};
use super::redraw::{runs, u};

/// Where one window's grid sits on grid 1.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Place {
    /// Top-left cell (a float may start off screen).
    pub row: i64,
    pub col: i64,
    pub width: usize,
    pub height: usize,
    /// A float's (`compindex`, `zindex`): higher is drawn later, on top.
    pub float: Option<(i64, i64)>,
    /// `win_hide` (another tab page) or external: not drawn.
    pub hidden: bool,
}

#[derive(Clone, Debug, Default)]
pub struct Windows {
    /// Every grid by id, grid 1 included.
    pub grids: BTreeMap<u64, Grid>,
    /// Every placed window grid (not grid 1).
    pub places: BTreeMap<u64, Place>,
    /// The cursor as nvim gives it: (grid, row, column).
    pub cursor: (u64, usize, usize),
}

fn i(a: &[Value], k: usize) -> i64 {
    a.get(k).and_then(Value::as_i64).unwrap_or(0)
}

fn f(a: &[Value], k: usize) -> f64 {
    let v = a.get(k);
    v.and_then(Value::as_f64)
        .or_else(|| v.and_then(Value::as_i64).map(|n| n as f64))
        .unwrap_or(0.0)
}

impl Windows {
    /// Applies a `grid_*` or `win_*` event; false for any other.
    pub fn event(&mut self, name: &str, a: &[Value]) -> bool {
        let g = u(a, 0) as u64;
        match name {
            "grid_resize" => {
                let (w, h) = (u(a, 1), u(a, 2));
                self.grids.entry(g).or_default().resize(w, h);
                if let Some(p) = self.places.get_mut(&g).filter(|p| p.float.is_some()) {
                    (p.width, p.height) = (w, h);
                }
            }
            "grid_clear" => self.grids.entry(g).or_default().clear(),
            "grid_destroy" => {
                self.grids.remove(&g);
                self.places.remove(&g);
            }
            "grid_cursor_goto" => self.cursor = (g, u(a, 1), u(a, 2)),
            "grid_line" => {
                let cells = a.get(3).and_then(Value::as_array).map_or(&[][..], |v| v);
                let grid = self.grids.entry(g).or_default();
                grid.line(u(a, 1), u(a, 2), &runs(cells));
            }
            "grid_scroll" => {
                let rows = i(a, 5);
                let grid = self.grids.entry(g).or_default();
                grid.scroll(u(a, 1), u(a, 2), u(a, 3), u(a, 4), rows);
            }
            "win_pos" => {
                let (row, col, width, height) = (i(a, 2), i(a, 3), u(a, 4), u(a, 5));
                self.places.insert(
                    g,
                    Place {
                        row,
                        col,
                        width,
                        height,
                        float: None,
                        hidden: false,
                    },
                );
            }
            "win_float_pos" => self.float(g, a),
            "win_hide" | "win_external_pos" => {
                if let Some(p) = self.places.get_mut(&g) {
                    p.hidden = true;
                }
            }
            "win_close" => {
                self.places.remove(&g);
            }
            // where each window's view of its buffer starts: nothing drawn from it yet
            "win_viewport" | "win_viewport_margins" | "win_extmark" => {}
            _ => return false,
        }
        true
    }

    /// `win_float_pos [grid, win, anchor, anchor_grid, anchor_row, anchor_col, mouse, zindex,
    /// compindex, screen_row, screen_col]`; before nvim 0.10 the last three are missing and
    /// the place is worked out from the anchor.
    fn float(&mut self, g: u64, a: &[Value]) {
        let (width, height) = self.grids.get(&g).map_or((0, 0), |x| (x.width, x.height));
        let (row, col) = if a.len() >= 11 {
            (i(a, 9), i(a, 10))
        } else {
            let anchor = a.get(2).and_then(Value::as_str).unwrap_or("NW");
            let base = self.origin(u(a, 3) as u64);
            let mut r = base.0 as f64 + f(a, 4);
            let mut c = base.1 as f64 + f(a, 5);
            if anchor.starts_with('S') {
                r -= height as f64;
            }
            if anchor.ends_with('E') {
                c -= width as f64;
            }
            (r.floor() as i64, c.floor() as i64)
        };
        let compindex = if a.len() >= 9 { i(a, 8) } else { i(a, 7) };
        let float = Some((compindex, i(a, 7)));
        let hidden = false;
        let place = Place {
            row,
            col,
            width,
            height,
            float,
            hidden,
        };
        self.places.insert(g, place);
    }

    /// A grid's top-left on the screen (grid 1, or an unplaced grid, at the origin).
    fn origin(&self, g: u64) -> (i64, i64) {
        self.places.get(&g).map_or((0, 0), |p| (p.row, p.col))
    }

    /// A cell of grid `g` on the screen, when the window is shown there.
    pub fn to_screen(&self, g: u64, row: usize, col: usize) -> Option<(usize, usize)> {
        if g == 1 {
            return Some((row, col));
        }
        let p = self.places.get(&g).filter(|p| !p.hidden)?;
        let (r, c) = (p.row + row as i64, p.col + col as i64);
        (r >= 0 && c >= 0).then_some((r as usize, c as usize))
    }

    /// The cursor's window when the tab page is split (two or more shown windows that aren't
    /// floats): where a note drawn rich in that window goes.
    pub fn split(&self) -> Option<Place> {
        let mut shown = self
            .places
            .values()
            .filter(|p| !p.hidden && p.float.is_none());
        shown.nth(1)?;
        self.places
            .get(&self.cursor.0)
            .filter(|p| !p.hidden && p.float.is_none())
            .copied()
    }

    /// The screen: grid 1 with every shown window's grid over it, floats last.
    pub fn compose(&self) -> Grid {
        let mut out = self.grids.get(&1).cloned().unwrap_or_default();
        let mut order: Vec<(&u64, &Place)> = self.places.iter().filter(|p| !p.1.hidden).collect();
        order.sort_by_key(|(g, p)| (p.float.is_some(), p.float.unwrap_or_default(), **g));
        for (g, p) in order {
            if let Some(grid) = self.grids.get(g) {
                over(&mut out, grid, p);
            }
        }
        out
    }
}

/// Copies `grid` onto `out` at its place, cut at the screen's edges; a split shows only its
/// outer size.
fn over(out: &mut Grid, grid: &Grid, p: &Place) {
    if out.width == 0 {
        return;
    }
    let (h, w) = match p.float {
        Some(_) => (grid.height, grid.width),
        None => (grid.height.min(p.height), grid.width.min(p.width)),
    };
    for r in 0..h {
        let sr = p.row + r as i64;
        if sr < 0 || sr as usize >= out.height {
            continue;
        }
        let base = sr as usize * out.width;
        for (c, cell) in grid.row(r).iter().enumerate().take(w) {
            let sc = p.col + c as i64;
            if sc >= 0 && (sc as usize) < out.width {
                out.cells[base + sc as usize] = cell.clone();
            }
        }
        // a wide character cut by the right edge keeps no stray right half
        let last = &mut out.cells[base + out.width - 1];
        if last.text.is_empty() {
            *last = Cell::default();
        }
    }
}

#[cfg(test)]
#[path = "windows_tests.rs"]
mod tests;
