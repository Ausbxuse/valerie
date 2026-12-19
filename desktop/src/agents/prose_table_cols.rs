//! A table's column widths as a browser's auto table, set as each cell's flex terms so every row
//! puts its columns on the same edges: a column is its longest cell wide when the table has the
//! room (the slack shared evenly), never narrower than its longest word; short of room, only the
//! columns with more text than that give way, each in proportion to what it can give.

use gpui::{Div, Styled, px};

use crate::agents::prose::Span;
use crate::fonts::sans_advance;
use crate::theme::size::{TABLE_GLYPH_EM, cp};

/// A column's least width (its longest word, a short cell whole) and its most (its longest cell
/// on one line), both with the cell's sides; `shrink` its flex shrink factor (`shrinks`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Width {
    pub least: f32,
    pub most: f32,
    shrink: f32,
}

impl Width {
    /// A cell of this column: `most` wide by default, an even share of any slack, giving way
    /// down to `least` and never past it (its text, however long, doesn't widen it).
    pub fn cell(self, d: Div) -> Div {
        let mut d = d.flex_basis(px(self.most)).min_w(px(self.least));
        let style = d.style();
        style.flex_grow = Some(1.0);
        style.flex_shrink = Some(self.shrink);
        d
    }
}

/// The least the table takes: below it, it pans sideways.
pub fn least(widths: &[Width]) -> f32 {
    widths.iter().map(|w| w.least).sum()
}

/// A cell this short (in characters) is kept on one line.
const WHOLE: usize = 16;
/// The room a column's longest word may ask (in glyphs): a longer one (a path, a hash) breaks.
const LONGEST_WORD: f32 = 28.0;
/// The least a column is (in glyphs).
const NARROWEST: f32 = 4.0;
/// Room a glyph is given beyond its advance (in ems): shaped at the screen's size, a word runs a
/// little wider than its advances at 1 px add up to (10 digits by ~2 px, enough to break one).
const SHAPING_EM: f32 = 0.04;

/// A cell's width on one line, and its longest word's (the whole cell when it is short), in the
/// sans face at `font` px as its spans are set (the header bold).
fn cell(spans: &[Span], font: f32) -> (f32, f32) {
    let w = |t: &str, s: &Span| {
        sans_advance(t, font, s.style.bold) + t.chars().count() as f32 * SHAPING_EM * font
    };
    let whole: f32 = spans.iter().map(|s| w(&s.text, s)).sum();
    let chars: usize = spans.iter().map(|s| s.text.chars().count()).sum();
    if chars <= WHOLE {
        return (whole, whole);
    }
    let words = spans
        .iter()
        .flat_map(|s| s.text.split_whitespace().map(move |t| w(t, s)));
    (whole, words.fold(0.0, f32::max))
}

/// The columns of `all` (the header first, then the rows; ragged rows count) set at `font` px.
pub fn widths(all: &[Vec<Vec<Span>>], font: f32) -> Vec<Width> {
    let cols = all.iter().map(Vec::len).max().unwrap_or(0);
    let glyph = font * TABLE_GLYPH_EM;
    let sides = 2.0 * cp(12.0);
    let widths = (0..cols)
        .map(|c| {
            let cells: Vec<(f32, f32)> = all
                .iter()
                .filter_map(|r| r.get(c))
                .map(|spans| cell(spans, font))
                .collect();
            let word = cells.iter().map(|c| c.1).fold(0.0, f32::max);
            let least = word.clamp(NARROWEST * glyph, LONGEST_WORD * glyph);
            let most = cells.iter().map(|c| c.0).fold(least, f32::max);
            Width {
                // whole px: gpui rounds its layout, never below a word's room
                least: (least + sides).ceil(),
                most: (most + sides).ceil(),
                shrink: 0.0,
            }
        })
        .collect();
    shrinks(widths)
}

/// Each column's shrink factor: CSS scales it by the column's basis (`most`), so `(most - least)
/// / most` takes the room from the columns in proportion to what each can give; all of them
/// scaled so the least that gives is 1, as factors summing under 1 would take only that share
/// of the room (the table stayed wider than its column).
fn shrinks(mut widths: Vec<Width>) -> Vec<Width> {
    let give = |w: &Width| (w.most - w.least) / w.most;
    let gives = widths.iter().map(give).filter(|g| *g > 0.0);
    let unit = gives.fold(f32::INFINITY, f32::min);
    for w in &mut widths {
        w.shrink = if give(w) > 0.0 { give(w) / unit } else { 0.0 };
    }
    widths
}

#[cfg(test)]
#[path = "prose_table_cols_tests.rs"]
mod tests;
