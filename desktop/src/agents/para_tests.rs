//! `para`'s rows without a window: pitches, the hit test, a selection's boxes.

use super::*;

const PLAIN: Seat = Seat {
    up: 10.0,
    down: 3.0,
    code: false,
    math: false,
    tight: false,
};

/// Spans at 10 px a character in `width`, rows 20.8 px.
fn rows(spans: &[(&str, Seat)], width: f32) -> Rows {
    let (mut text, mut pieces) = (String::new(), Vec::new());
    for (tag, (t, seat)) in spans.iter().enumerate() {
        let at = text.len();
        text.push_str(t);
        let pad = if seat.code { 3.0 } else { 0.0 };
        pieces.push(Piece {
            range: at..text.len(),
            xs: (0..=t.len()).map(|i| i as f32 * 10.0).collect(),
            pad: (pad, pad),
            tag,
            glue: false,
        });
    }
    let seats = spans.iter().map(|s| s.1).collect();
    Rows::new(pieces, (text, seats), (20.8, (12.0, 3.0)), width)
}

fn code() -> Seat {
    Seat {
        code: true,
        ..PLAIN
    }
}

#[test]
fn only_a_row_with_code_is_taller() {
    let r = rows(
        &[("aaaa ", PLAIN), ("bb", code()), (" cccc dddd", PLAIN)],
        130.0,
    );
    let tops: Vec<f32> = r.rows.iter().map(|r| r.top).collect();
    assert_eq!(tops.len(), 2);
    assert!((tops[1] - 22.4).abs() < 0.01, "{tops:?}");
    assert!((r.height() - 43.2).abs() < 0.01);
    // its text sits a CSS px lower, as the tint's half leading pushes it
    assert!((r.rows[0].base - (baseline(20.8, (12.0, 3.0)) + 0.8)).abs() < 0.01);
}

#[test]
fn a_tall_formula_grows_its_row_a_small_one_does_not() {
    let seat = |up, down| Seat {
        up,
        down,
        code: false,
        tight: false,
        math: true,
    };
    assert!((rows(&[("a ", PLAIN), ("x", seat(10.0, 3.0))], 99.0).height() - 20.8).abs() < 0.01);
    assert!(rows(&[("x", seat(40.0, 30.0))], 99.0).height() >= 72.0);
}

#[test]
fn bytes_under_points_and_back() {
    let r = rows(&[("aaaa bbbb cccc", PLAIN)], 90.0);
    assert_eq!(r.index_at(14.0, 5.0, true), 1);
    assert_eq!(r.index_at(16.0, 5.0, true), 2);
    assert_eq!(r.index_at(16.0, 5.0, false), 1);
    // past the first row's end: before its hanging blank
    assert_eq!(r.index_at(300.0, 5.0, true), 9);
    assert_eq!(r.index_at(21.0, 25.0, true), 12);
    assert_eq!(r.index_at(300.0, 25.0, true), 14);
    assert_eq!(r.index_at(50.0, -3.0, true), 0);
    assert_eq!(r.index_at(0.0, 99.0, true), 14);
    assert_eq!(r.place(12), Some((20.0, 20.8)));
    assert_eq!(r.place(14), Some((40.0, 20.8)));
}

#[test]
fn a_selection_stays_inside_a_chip() {
    let r = rows(&[("a ", PLAIN), ("bc", code()), (" d", PLAIN)], 500.0);
    let row = &r.rows[0];
    let all = r.bands(row, &(0..6));
    assert_eq!(all.len(), 3, "{all:?}");
    assert_eq!((all[0].x, all[0].y), ((0.0, 20.0), (0.0, row.h)));
    assert_eq!(
        (all[1].x, all[1].y),
        ((20.0, 46.0), r.chip(row, &row.frags[1]))
    );
    assert!(all[1].round.0 > 0.0 && all[1].round.0 == all[1].round.1);
    // from inside the code: square at the cut, round at its end
    let part = r.bands(row, &(3..6))[0];
    assert_eq!((part.x.0, part.round.0), (33.0, 0.0));
    assert!(part.round.1 > 0.0);
    assert_eq!(r.bands(row, &(4..6))[0].x, (46.0, 66.0));
}

#[test]
fn a_chip_stays_in_its_row() {
    let tall = Seat {
        up: 15.0,
        down: 6.0,
        ..code()
    };
    let r = rows(&[("bc", tall)], 500.0);
    let (t, b) = r.chip(&r.rows[0], &r.rows[0].frags[0]);
    assert!(t >= 0.0 && b <= r.height() + 0.01, "{t}..{b}");
}
