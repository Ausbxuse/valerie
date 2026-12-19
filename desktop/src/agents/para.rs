//! A paragraph laid out in rows as iter-864's: each row as tall as what it holds (inline code
//! makes it 2 CSS px taller, a formula as much as it needs), where a byte is and which byte is
//! under a point, and the boxes of a selection. No window needed.

use std::ops::Range;

use super::para_wrap::{Frag, Piece, wrap};
use crate::theme::size::{CHIP_RADIUS, CODE_CHIP, CODE_ROW};

/// How a span sits on its row: its font's ascent and descent (a formula's height over and depth
/// under the baseline).
#[derive(Clone, Copy, Debug)]
pub struct Seat {
    pub up: f32,
    pub down: f32,
    pub code: bool,
    pub math: bool,
    /// Inline code in a note: its row as tall as any other.
    pub tight: bool,
}

/// One row: its frags, its top, height and baseline from the paragraph's top.
#[derive(Debug)]
pub struct Row {
    pub frags: Vec<Frag>,
    pub top: f32,
    pub h: f32,
    pub base: f32,
}

#[derive(Debug, Default)]
pub struct Rows {
    pub rows: Vec<Row>,
    pub text: String,
    pub seats: Vec<Seat>,
}

/// The baseline of a row `h` tall whose main font is `font` (ascent, descent), centred in it.
pub fn baseline(h: f32, font: (f32, f32)) -> f32 {
    (h - font.0 - font.1) / 2.0 + font.0
}

/// A selection's box on a row, from the row's corner; `round`: its left and right corners'.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Band {
    pub x: (f32, f32),
    pub y: (f32, f32),
    pub round: (f32, f32),
}

impl Rows {
    /// `pieces` of `text` in `width`, rows `lh` tall whose main font is `font`. Inline code that
    /// fits a row moves to the next whole; only a longer one breaks.
    pub fn new(
        mut pieces: Vec<Piece>,
        (text, seats): (String, Vec<Seat>),
        (lh, font): (f32, (f32, f32)),
        width: f32,
    ) -> Rows {
        for p in &mut pieces {
            let w = p.xs[p.xs.len() - 1] + p.pad.0 + p.pad.1;
            p.glue = seats[p.tag].math || seats[p.tag].code && w <= width;
        }
        let b0 = baseline(lh, font);
        let mut top = 0.0;
        let rows = wrap(&pieces, &text, width).into_iter().map(|frags| {
            let (mut up, mut down, mut extra) = (0.0f32, 0.0f32, 0.0);
            for s in frags.iter().map(|f| seats[f.tag]) {
                if s.math {
                    // the room a formula needs past the pitch, a px spare
                    up = up.max(s.up + 1.0 - b0);
                    down = down.max(s.down + 1.0 - (lh - b0));
                }
                if s.code && !s.tight {
                    extra = CODE_ROW();
                }
            }
            let (h, base) = (lh + up + down + extra, top + b0 + extra / 2.0 + up);
            let row = Row {
                frags,
                top,
                h,
                base,
            };
            top += h;
            row
        });
        let rows = rows.collect();
        Rows { rows, text, seats }
    }

    pub fn height(&self) -> f32 {
        self.rows.last().map_or(0.0, |r| r.top + r.h)
    }

    /// The widest row, without its hanging blanks.
    pub fn width(&self) -> f32 {
        let ends = self.rows.iter().filter_map(|r| r.frags.last());
        ends.map(|f| f.x + f.ink(&self.text) + f.pad.1)
            .fold(0.0, f32::max)
    }

    /// The byte at (`x`, `y`): over the first row the start, under the last the end. `nearest`
    /// the boundary closest to `x` (a drag's end), else the start of the character under it.
    pub fn index_at(&self, x: f32, y: f32, nearest: bool) -> usize {
        if y < 0.0 {
            return 0;
        }
        let Some(r) = self.rows.iter().position(|r| y < r.top + r.h) else {
            return self.text.len();
        };
        let row = &self.rows[r].frags;
        let (Some(first), Some(last)) = (row.first(), row.last()) else {
            return 0;
        };
        if x <= first.x {
            return first.range.start;
        }
        if x >= last.x_of(last.range.end) {
            // past the row's end: before its hanging blank, unless it is the last row
            let (start, end) = (first.range.start, last.range.end);
            let words = start + self.text[start..end].trim_end().len();
            return if r + 1 == self.rows.len() { end } else { words };
        }
        let places = row.iter().flat_map(|f| {
            let bytes = f.range.start..=f.range.end;
            bytes
                .filter(|&b| self.text.is_char_boundary(b))
                .map(move |b| (b, f.x_of(b)))
        });
        if nearest {
            let d = |p: &(usize, f32)| (p.1 - x).abs();
            return places
                .min_by(|a, b| d(a).total_cmp(&d(b)))
                .map_or(0, |p| p.0);
        }
        // the last boundary at or left of x that isn't its frag's end
        let starts = places.filter(|&(b, at)| at <= x && row.iter().any(|f| f.range.contains(&b)));
        starts.map(|p| p.0).max().unwrap_or(first.range.start)
    }

    /// Where byte `b` is drawn: its x and its row's top.
    pub fn place(&self, b: usize) -> Option<(f32, f32)> {
        let on = |r: &&Row| r.frags.last().is_none_or(|f| b < f.range.end);
        let row = self.rows.iter().find(on).or(self.rows.last())?;
        let f = row.frags.iter().find(|f| b < f.range.end);
        let f = f.or(row.frags.last());
        Some((f.map_or(0.0, |f| f.x_of(b)), row.top))
    }

    /// The top and bottom of an inline code's tint (from the paragraph's top): its font's box
    /// grown alike over and under, kept in its row.
    pub fn chip(&self, row: &Row, f: &Frag) -> (f32, f32) {
        let seat = self.seats[f.tag];
        let (t, b) = (
            row.base - seat.up - CODE_CHIP().1,
            row.base + seat.down + CODE_CHIP().1,
        );
        let (t, b) = match row.top - t {
            over if over > 0.0 => (row.top, b + over),
            _ => (t, b),
        };
        match b - (row.top + row.h) {
            under if under > 0.0 => ((t - under).max(row.top), row.top + row.h),
            _ => (t, b),
        }
    }

    /// The selected bytes' boxes on `row` (y from the paragraph's top): the row's height over
    /// words, the tint's own box over inline code, round where it reaches the tint's ends.
    pub fn bands(&self, row: &Row, sel: &Range<usize>) -> Vec<Band> {
        let mut out: Vec<Band> = Vec::new();
        for f in &row.frags {
            let (s, e) = (sel.start.max(f.range.start), sel.end.min(f.range.end));
            if s >= e {
                continue;
            }
            let (first, last) = (s == f.range.start, e == f.range.end);
            let left = f.x_of(s) - if first { f.pad.0 } else { 0.0 };
            let right = f.x_of(e) + if last { f.pad.1 } else { 0.0 };
            if self.seats[f.tag].code {
                let end = f.x + f.ink(&self.text) + f.pad.1;
                let x = (left, right.min(end));
                let y = self.chip(row, f);
                if x.1 > x.0 {
                    let r = CHIP_RADIUS().min((y.1 - y.0) / 2.0).min(x.1 - x.0);
                    let at = |on: bool| if on { r } else { 0.0 };
                    let round = (at(first), at(last || right >= end));
                    out.push(Band { x, y, round });
                }
                continue;
            }
            let y = (row.top, row.top + row.h);
            match out.last_mut() {
                // one band over neighbouring words in different looks
                Some(p) if p.y == y && p.round == (0.0, 0.0) && (p.x.1 - left).abs() < 0.5 => {
                    p.x.1 = right;
                }
                _ => out.push(Band {
                    x: (left, right),
                    y,
                    round: (0.0, 0.0),
                }),
            }
        }
        out
    }
}

#[cfg(test)]
#[path = "para_tests.rs"]
mod tests;
