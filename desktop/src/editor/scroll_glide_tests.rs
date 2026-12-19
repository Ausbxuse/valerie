//! Tests of the grid's smooth scroll: the region's rows glide from their old place, a far jump
//! only its last rows, and the scrolled window found from nvim's viewport deltas.

use rmpv::Value;

use super::*;

const LH: f32 = 20.0;

/// A grid `rows` high whose row `r` reads `first + r`.
fn grid(first: usize, rows: usize) -> Grid {
    let mut g = Grid::default();
    g.resize(3, rows);
    for r in 0..rows {
        g.line(r, 0, &[(format!("{}", first + r), Some(0), 1)]);
    }
    g
}

fn whole(rows: usize) -> Region {
    Region {
        top: 0,
        bot: rows,
        left: 0,
        right: 3,
    }
}

fn shown(v: &SlideView) -> Vec<(f32, String)> {
    v.rows
        .iter()
        .map(|(at, cells)| (*at, cells[0].text.clone()))
        .collect()
}

#[test]
fn a_scroll_glides_the_rows_from_their_old_place() {
    let mut s = Slide::default();
    let moved = s.flush((&grid(0, 5), &grid(2, 5)), Some((whole(5), 2)), LH);
    assert_eq!(moved, Some(2.0 * LH));
    assert_eq!(s.offset(), 2.0 * LH);
    // the first frame draws the old screen where it was: row 0 still reads 0
    let v = s.view(LH, 1.0).unwrap();
    assert!(shown(&v).contains(&(0.0, "0".into())), "{:?}", shown(&v));
    assert!(shown(&v).contains(&(4.0, "4".into())));
    let mut n = 0;
    while s.step(1.0 / 60.0) {
        n += 1;
    }
    assert!((6..=12).contains(&n), "settles in about 150 ms: {n} frames");
    assert!(s.view(LH, 1.0).is_none());
}

#[test]
fn a_far_jump_glides_only_its_last_rows() {
    let mut s = Slide::default();
    s.flush((&grid(0, 5), &grid(100, 5)), Some((whole(5), 100)), LH);
    assert_eq!(s.offset(), FAR_LINES as f32 * LH);
    let v = s.view(LH, 1.0).unwrap();
    // the new screen's first row sits FAR_LINES down, the old screen's end right above it
    let rows = shown(&v);
    assert!(rows.contains(&(4.0, "100".into())), "{rows:?}");
    assert!(rows.contains(&(3.0, "4".into())), "{rows:?}");
}

#[test]
fn a_scroll_mid_glide_adds_on() {
    let mut s = Slide::default();
    s.flush((&grid(0, 9), &grid(3, 9)), Some((whole(9), 3)), LH);
    s.step(0.02);
    let was = s.offset();
    s.flush((&grid(3, 9), &grid(6, 9)), Some((whole(9), 3)), LH);
    assert!((s.offset() - (was + 3.0 * LH)).abs() < 1e-3);
}

#[test]
fn the_scrolled_window_comes_from_its_viewport_delta() {
    let ev = |name: &str, args: Vec<Value>| Value::Array(vec![name.into(), Value::Array(args)]);
    let mut s = Screen::default();
    let pos = [2, 1000, 1, 0, 3, 5].map(Value::from).to_vec();
    let view = [2, 1000, 10, 15, 12, 0, 40, 3].map(Value::from).to_vec();
    s.apply(&[ev("win_pos", pos), ev("win_viewport", view)]);
    let reg = Region {
        top: 1,
        bot: 6,
        left: 0,
        right: 3,
    };
    assert_eq!(s.scrolled(), Some((reg, 3)));
    assert_eq!(s.scrolled(), None, "taken");
}
