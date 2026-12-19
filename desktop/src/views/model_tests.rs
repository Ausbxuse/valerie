//! The views model's rules: arrangements tile the stage, the keys step and cycle, a narrow stage shows fewer, the run scrolls past its edges.

use super::*;

#[test]
fn ten_arrangements_each_tiles_the_stage() {
    assert_eq!([1u8, 2, 3, 4].map(|n| arrangements(n).len()), [1, 2, 3, 4]);
    for n in 1..=MAX {
        for a in arrangements(n) {
            assert_eq!(a.rects.len(), n as usize, "{}", a.name);
            let area: f32 = a.rects.iter().map(|r| (r[2] - r[0]) * (r[3] - r[1])).sum();
            assert!((area - 1.0).abs() < 1e-4, "{}", a.name);
        }
    }
}

#[test]
fn keys_step_set_and_cycle() {
    let mut v = Views {
        shown: 2,
        ..Views::default()
    };
    // from the free strip: one more than it shows
    v.apply(Op::Step(1));
    assert_eq!(v.n, Some(3));
    for (op, n, arr) in [
        (Op::Step(1), 4, 0),
        (Op::Step(1), 4, 0),
        (Op::Next, 4, 1),
        (Op::Step(-1), 3, 0),
        (Op::Next, 3, 1),
        (Op::Next, 3, 2),
        (Op::Next, 3, 0),
        (Op::Set(2), 2, 0),
        (Op::Next, 2, 1),
        (Op::Set(4), 4, 1),
        (Op::Step(-1), 3, 0),
        (Op::Set(1), 1, 0),
        (Op::Step(-1), 1, 0),
        (Op::Set(9), 4, 1),
    ] {
        v.apply(op);
        assert_eq!((v.n, v.arrangement(n)), (Some(n), arr), "{op:?}");
    }
}

#[test]
fn a_narrow_stage_or_few_columns_show_fewer() {
    for (w, n) in [
        (250.0, 1),
        (549.0, 1),
        (550.0, 2),
        (830.0, 3),
        (1110.0, 4),
        (3000.0, 4),
    ] {
        assert_eq!(Views::cap(w, 10.0), n, "{w}");
    }
    let v = Views {
        n: Some(4),
        ..Views::default()
    };
    assert_eq!(v.effective(2, 2000.0, 10.0), 2);
    assert_eq!(v.effective(6, 700.0, 10.0), 2);
    assert_eq!(v.effective(6, 2000.0, 10.0), 4);
}

#[test]
fn the_run_scrolls_only_past_its_edges() {
    // cols, slots, focus, first before -> first
    for (c, k, f, was, want) in [
        (2, 3, 1, 0, 0),
        (5, 2, 1, 0, 0),
        (5, 2, 2, 0, 1),
        (5, 2, 4, 1, 3),
        (5, 2, 3, 3, 3),
        (5, 2, 2, 3, 2),
        (5, 3, 0, 9, 0),
    ] {
        assert_eq!(first(c, k, f, was), want, "{c} {k} {f} {was}");
    }
}

#[test]
fn slot_edges_split_the_gap() {
    assert_eq!(edge(0.0, 1000.0, 10.0, true), 0.0);
    assert_eq!(edge(0.5, 1000.0, 10.0, true), 505.0);
    assert_eq!(edge(0.5, 1000.0, 10.0, false), 495.0);
    assert_eq!(edge(1.0, 1000.0, 10.0, false), 1000.0);
}
