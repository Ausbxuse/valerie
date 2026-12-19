//! Box shapes: every character in the range drawn, lines reaching the cell's edges so neighbours join, doubles and blocks, a column of verticals unbroken across rows.

use super::*;
use crate::term::boxshapes::prims;
const CW: f32 = 7.8;
const LH: f32 = 20.0;

fn rects(c: char) -> Vec<(f32, f32, f32, f32)> {
    prims(c, CW, LH, 1.0)
        .unwrap()
        .into_iter()
        .filter_map(|p| match p {
            Prim::Rect { x, y, w, h, .. } => Some((x, y, x + w, y + h)),
            _ => None,
        })
        .collect()
}

#[test]
fn every_char_in_range_has_shapes() {
    for u in 0x2500..=0x259F {
        let c = char::from_u32(u).unwrap();
        let p = prims(c, CW, LH, 1.0).unwrap_or_else(|| panic!("U+{u:04X}"));
        assert!(!p.is_empty(), "U+{u:04X}");
        for q in p {
            if let Prim::Rect { x, y, w, h, .. } = q {
                assert!(w > 0.0 && h > 0.0, "U+{u:04X} {q:?}");
                assert!(
                    x >= -1e-3 && y >= -1e-3 && x + w <= CW + 1e-3 && y + h <= LH + 1e-3,
                    "U+{u:04X} {q:?}"
                );
            }
        }
    }
    assert!(prims('a', CW, LH, 1.0).is_none());
}

#[test]
fn lines_reach_the_cell_edges_so_neighbours_join() {
    // ─ spans the full width at the same height in every cell
    let h = rects('─');
    assert_eq!(h.len(), 2);
    assert!(h.iter().any(|r| r.0 == 0.0) && h.iter().any(|r| (r.2 - CW).abs() < 1e-4));
    assert!(h.iter().all(|r| (r.1 - (LH / 2.0 - 0.5)).abs() < 1e-4));
    // │ spans the full height, centred, so rows join
    let v = rects('│');
    assert!(v.iter().any(|r| r.1 == 0.0) && v.iter().any(|r| r.3 == LH));
    assert!(v.iter().all(|r| (r.0 - (CW / 2.0 - 0.5)).abs() < 1e-4));
    // ┌ meets in a corner: the arms overlap at the centre square
    let c = rects('┌');
    let hz = c.iter().find(|r| r.3 - r.1 < 2.0).unwrap();
    let vt = c.iter().find(|r| r.2 - r.0 < 2.0).unwrap();
    assert!(hz.0 <= vt.0 && hz.1 >= vt.1, "{c:?}");
    // ━ is heavier than ─
    let hv = rects('━');
    assert!(hv[0].3 - hv[0].1 > h[0].3 - h[0].1);
}

#[test]
fn double_lines_and_corners() {
    // ═: two full-width lines
    let d = rects('═');
    let mut ys: Vec<f32> = d.iter().map(|r| r.1).collect();
    ys.sort_by(f32::total_cmp);
    ys.dedup();
    assert_eq!(ys.len(), 2, "{d:?}");
    // ╔: the outer lines meet at the outer corner, the inner at the inner one
    let c = rects('╔');
    let (cx, cy, g) = (CW / 2.0, LH / 2.0, 1.0);
    assert!(
        c.iter()
            .any(|r| (r.0 - (cx - g - 0.5)).abs() < 1e-4 && (r.1 - (cy - g - 0.5)).abs() < 1e-4)
    );
    assert!(
        c.iter()
            .any(|r| (r.0 - (cx + g - 0.5)).abs() < 1e-4 && (r.1 - (cy + g - 0.5)).abs() < 1e-4)
    );
    // blocks: █ fills the cell, ▄ the lower half, ░ is a light shade
    assert_eq!(rects('█'), [(0.0, 0.0, CW, LH)]);
    assert_eq!(rects('▄'), [(0.0, LH / 2.0, CW, LH)]);
    assert!(
        matches!(prims('░', CW, LH, 1.0).unwrap()[0], Prim::Rect { alpha, .. } if alpha == 0.25)
    );
}

/// A column of │ ├ └ down rows of an agent code block (18 px rows of 12 px
/// text, 7.22 px cells, scale 1.25, rows at fractional y) is one unbroken
/// vertical span: each row's line starts where the one above ends.
#[test]
fn a_column_of_verticals_is_one_continuous_span() {
    let (cw, lh, scale) = (7.22, 18.0, 1.25);
    let (x, y0) = (13.0 + 4.0 * cw, 101.3);
    let mut spans: Vec<(f32, f32, f32, f32)> = Vec::new(); // x, w, top, bottom
    for (row, c) in ['│', '├', '│', '│', '└'].into_iter().enumerate() {
        let y = y0 + row as f32 * lh;
        spans.extend(
            place(c, x, y, cw, lh, scale)
                .into_iter()
                .filter_map(|p| match p {
                    Placed::Rect { x, y, w, h, .. } if h > w => Some((x, w, y, y + h)),
                    _ => None,
                }),
        );
    }
    spans.sort_by(|a, b| a.2.total_cmp(&b.2));
    let (x0, w0) = (spans[0].0, spans[0].1);
    assert!(
        (spans[0].2 - snap(y0, scale)).abs() < 1e-4,
        "starts at the first row's top"
    );
    let mut bottom = spans[0].3;
    for s in &spans[1..] {
        assert_eq!((s.0, s.1), (x0, w0), "one column, one width: {spans:?}");
        assert!(s.2 <= bottom + 1e-4, "a gap at {bottom}: {spans:?}");
        bottom = bottom.max(s.3);
    }
    // down to the middle of the last row (└ turns there)
    assert!(
        bottom > y0 + 4.5 * lh - 1.0 && bottom < y0 + 4.5 * lh + 1.0,
        "{bottom}"
    );
}
