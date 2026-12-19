//! nvim's screen as a grid of cells (ext_linegrid): each cell's text and highlight id, resized, cleared, scrolled and written line by line as `redraw` says.

/// One cell: its grapheme (empty for a wide character's right half) and its highlight id.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cell {
    pub text: String,
    pub hl: u64,
}

impl Default for Cell {
    fn default() -> Self {
        Cell {
            text: " ".into(),
            hl: 0,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Grid {
    pub width: usize,
    pub height: usize,
    /// Row-major, `width * height` long.
    pub cells: Vec<Cell>,
}

impl Grid {
    pub fn row(&self, row: usize) -> &[Cell] {
        if row >= self.height {
            return &[];
        }
        &self.cells[row * self.width..(row + 1) * self.width]
    }

    /// One row as text (a wide character once).
    #[cfg(test)]
    pub fn row_text(&self, row: usize) -> String {
        self.row(row).iter().map(|c| c.text.as_str()).collect()
    }

    /// Keeps the top-left part that still fits; new cells are blank.
    pub fn resize(&mut self, width: usize, height: usize) {
        let mut cells = vec![Cell::default(); width * height];
        for r in 0..height.min(self.height) {
            for c in 0..width.min(self.width) {
                cells[r * width + c] = std::mem::take(&mut self.cells[r * self.width + c]);
            }
        }
        *self = Grid {
            width,
            height,
            cells,
        };
    }

    pub fn clear(&mut self) {
        self.cells.fill(Cell::default());
    }

    /// Writes `(text, hl, repeat)` runs from `col` on; a run without hl keeps the one before.
    pub fn line(&mut self, row: usize, mut col: usize, runs: &[(String, Option<u64>, usize)]) {
        if row >= self.height {
            return;
        }
        let mut hl = 0;
        for (text, id, repeat) in runs {
            hl = id.unwrap_or(hl);
            for _ in 0..*repeat {
                if col < self.width {
                    self.cells[row * self.width + col] = Cell {
                        text: text.clone(),
                        hl,
                    };
                }
                col += 1;
            }
        }
    }

    /// `grid_scroll`: rows `top..bot` of columns `left..right` move up by `rows` (down when
    /// negative). The rows left behind keep stale cells; nvim redraws them in the same batch.
    pub fn scroll(&mut self, top: usize, bot: usize, left: usize, right: usize, rows: i64) {
        let (bot, right) = (bot.min(self.height), right.min(self.width));
        if top >= bot || left >= right || rows == 0 {
            return;
        }
        let w = self.width;
        let n = rows.unsigned_abs() as usize;
        let moves: Vec<(usize, usize)> = if rows > 0 {
            (top..bot.saturating_sub(n)).map(|r| (r, r + n)).collect()
        } else {
            (top + n..bot).rev().map(|r| (r, r - n)).collect()
        };
        for (dst, src) in moves {
            for c in left..right {
                self.cells[dst * w + c] = self.cells[src * w + c].clone();
            }
        }
    }
}
