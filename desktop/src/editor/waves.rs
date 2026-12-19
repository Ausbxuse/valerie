//! A rendered note's diagnostics (iter-864's): a wavy line under the exact words, and a dot in the left margin beside an error.

use std::ops::Range;

use gpui::{Bounds, Corners, Pixels, UnderlineStyle, Window, fill, point, px, size};

use super::caret::drawn;
use super::decor::Diag;
use super::live::Read;
use super::live_el::piece;
use crate::agents::prose_text::Hit;
use crate::theme::decor::Pal;
use crate::theme::{Theme, size as sz};

/// One diagnostic on the drawn note: its block, the bytes of that block's text, its severity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wave {
    block: usize,
    at: Range<usize>,
    sev: u8,
}

/// The diagnostics drawn; one past its block's end stops there.
pub fn waves(lines: &[String], read: &Read, diags: &[Diag]) -> Vec<Wave> {
    let place = |line: i64, col: usize| drawn(lines, read, (usize::try_from(line).ok()?, col));
    let wave = |d: &Diag| {
        let (block, from) = place(d.lnum, d.col)?;
        let (last, to) = place(d.end_lnum, d.end_col)?;
        let to = if last == block { to } else { usize::MAX };
        Some(Wave {
            block,
            at: from..to.max(from + 1),
            sev: d.sev,
        })
    };
    diags.iter().filter_map(wave).collect()
}

pub fn paint(waves: &[Wave], hits: &[Hit], column: Bounds<Pixels>, t: &Theme, window: &mut Window) {
    let pal = Pal::of(t);
    for w in waves {
        let color = match w.sev {
            1 => pal.err,
            2 => pal.warn,
            3 => t.blue,
            _ => t.text_3,
        };
        let rows = rows(w, hits);
        if let (1, Some(row)) = (w.sev, rows.first()) {
            let d = px(sz::NOTE_DIAG_DOT);
            let x = column.left() + px(sz::COLUMN_GUTTER() * 0.5) - d / 2.0;
            let dot = Bounds::new(point(x, row.center().y - d / 2.0), size(d, d));
            window.paint_quad(fill(dot, color).corner_radii(Corners::all(d / 2.0)));
        }
        let style = UnderlineStyle {
            thickness: px(1.0),
            color: Some(color),
            wavy: true,
        };
        for r in rows {
            let y = r.top() + r.size.height * sz::NOTE_WAVE_Y;
            window.paint_underline(point(r.left(), y), r.size.width, &style);
        }
    }
}

/// The rows a wave's words are drawn on.
fn rows(w: &Wave, hits: &[Hit]) -> Vec<Bounds<Pixels>> {
    let Some(h) = piece(hits, w.block, w.at.start) else {
        return Vec::new();
    };
    let tall = h.layout.line_height();
    let mut out: Vec<Bounds<Pixels>> = Vec::new();
    for off in w.at.clone() {
        let Some(p) = h.layout.position(off - h.base) else {
            break;
        };
        match out.last_mut() {
            Some(row) if row.top() == p.y => row.size.width = p.x - row.left(),
            _ => out.push(Bounds::new(p, size(px(0.0), tall))),
        }
    }
    // the last character's own width
    if let (Some(row), Some(p)) = (out.last_mut(), h.layout.position(w.at.end - h.base))
        && row.top() == p.y
    {
        row.size.width = p.x - row.left();
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diagnostic_lies_under_its_drawn_words() {
        let md = "# T\n\nget **sixx** hours\nand moer";
        let lines: Vec<String> = md.lines().map(String::from).collect();
        let diag = |lnum, col, end_col, sev| Diag {
            lnum,
            col,
            end_lnum: lnum,
            end_col,
            sev,
            ..Diag::default()
        };
        let diags = [diag(3, 6, 10, 1), diag(4, 4, 8, 2), diag(4, 0, 3, 4)];
        let wave = |at, sev| Wave { block: 1, at, sev };
        let got = waves(&lines, &Read::of(&lines, None), &diags);
        assert_eq!(got, [wave(4..8, 1), wave(19..23, 2), wave(15..18, 4)]);
    }

    #[test]
    fn a_diagnostic_covers_its_characters() {
        let d = Diag {
            lnum: 2,
            col: 3,
            end_lnum: 2,
            end_col: 5,
            ..Diag::default()
        };
        let on = |l, c| d.covers((l, c));
        assert_eq!(
            [on(2, 2), on(2, 3), on(2, 4), on(2, 5), on(1, 3)],
            [false, true, true, false, false]
        );
        let empty = Diag {
            end_col: 3,
            ..d.clone()
        };
        assert!(empty.covers((2, 3)) && !empty.covers((2, 4)));
    }
}
