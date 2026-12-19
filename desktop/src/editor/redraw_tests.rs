//! Tests of `redraw`: recorded-shape batches in, the grid, highlights, cursor and flushes out.

use rmpv::Value;

use super::{Hl, Screen, Shape};

fn v(s: &str) -> Value {
    Value::from(s)
}

fn a(items: Vec<Value>) -> Value {
    Value::Array(items)
}

/// One batch: `[name, args...]`.
fn batch(name: &str, calls: Vec<Vec<Value>>) -> Value {
    let mut b = vec![v(name)];
    b.extend(calls.into_iter().map(a));
    a(b)
}

fn screen(w: u64, h: u64) -> Screen {
    let mut s = Screen::default();
    s.apply(&[batch(
        "grid_resize",
        vec![vec![1.into(), w.into(), h.into()]],
    )]);
    s
}

fn line(row: u64, col: u64, cells: Vec<Value>) -> Value {
    batch(
        "grid_line",
        vec![vec![
            1.into(),
            row.into(),
            col.into(),
            a(cells),
            false.into(),
        ]],
    )
}

#[test]
fn grid_lines_and_repeats() {
    let cases: Vec<(Vec<Value>, &str, Vec<u64>)> = vec![
        (
            vec![a(vec![v("h"), 3.into()]), a(vec![v("i")])],
            "hi    ",
            vec![3, 3, 0],
        ),
        (
            vec![a(vec![v("-"), 2.into(), 4.into()])],
            "----  ",
            vec![2, 2, 2],
        ),
        (
            vec![a(vec![v("x"), 1.into(), 9.into()])],
            "xxxxxx",
            vec![1, 1, 1],
        ),
        (
            vec![a(vec![v("漢"), 5.into()]), a(vec![v("")])],
            "漢    ",
            vec![5, 5, 0],
        ),
    ];
    for (cells, text, hls) in cases {
        let mut s = screen(6, 2);
        s.apply(&[line(1, 0, cells)]);
        assert_eq!(s.grid.row_text(1), text);
        let got: Vec<u64> = s.grid.row(1)[..3].iter().map(|c| c.hl).collect();
        assert_eq!(got, hls, "{text}");
    }
}

#[test]
fn scroll_moves_rows_up_and_down() {
    for (rows, want) in [(1i64, ["b", "c", "c"]), (-1, ["a", "a", "b"])] {
        let mut s = screen(1, 3);
        for (r, t) in ["a", "b", "c"].iter().enumerate() {
            s.apply(&[line(r as u64, 0, vec![a(vec![v(t)])])]);
        }
        let args = vec![
            1.into(),
            0.into(),
            3.into(),
            0.into(),
            1.into(),
            rows.into(),
            0.into(),
        ];
        s.apply(&[batch("grid_scroll", vec![args])]);
        let got: Vec<String> = (0..3).map(|r| s.grid.row_text(r)).collect();
        assert_eq!(got, want, "rows {rows}");
    }
}

#[test]
fn flush_ends_a_batch() {
    let mut s = screen(2, 1);
    assert!(!s.apply(&[batch(
        "grid_cursor_goto",
        vec![vec![1.into(), 0.into(), 1.into()]]
    )]));
    assert_eq!(s.cursor, (0, 1));
    assert!(s.apply(&[batch("flush", vec![vec![]])]));
}

#[test]
fn other_grids_are_not_drawn() {
    let mut s = screen(2, 1);
    s.apply(&[batch(
        "grid_line",
        vec![vec![2.into(), 0.into(), 0.into(), a(vec![a(vec![v("z")])])]],
    )]);
    assert_eq!(s.grid.row_text(0), "  ");
}

#[test]
fn highlights_and_default_colours() {
    let mut s = Screen::default();
    let attrs = Value::Map(vec![
        (v("foreground"), 0xff0000.into()),
        (v("bold"), true.into()),
        (v("undercurl"), true.into()),
    ]);
    s.apply(&[
        batch(
            "hl_attr_define",
            vec![vec![7.into(), attrs, Value::Map(vec![]), a(vec![])]],
        ),
        batch(
            "default_colors_set",
            vec![vec![0xeeeeee.into(), 0x111111.into(), (-1).into()]],
        ),
    ]);
    let want = Hl {
        fg: Some(0xff0000),
        bold: true,
        undercurl: true,
        ..Hl::default()
    };
    assert_eq!(s.hl[&7], want);
    assert_eq!(s.default, (0xeeeeee, 0x111111));
}

#[test]
fn cursor_shape_follows_the_mode() {
    let mode = |shape: &str, pct: u64| {
        Value::Map(vec![
            (v("cursor_shape"), v(shape)),
            (v("cell_percentage"), pct.into()),
        ])
    };
    let mut s = Screen::default();
    let list = a(vec![
        mode("block", 0),
        mode("vertical", 25),
        mode("horizontal", 20),
    ]);
    s.apply(&[batch("mode_info_set", vec![vec![true.into(), list]])]);
    for (name, ix, want, word) in [
        ("normal", 0u64, Shape::Block, "NORM"),
        ("insert", 1, Shape::Vertical(25), "INSR"),
        ("replace", 2, Shape::Horizontal(20), "RPLC"),
        ("visual", 0, Shape::Block, "VISL"),
        ("cmdline_normal", 0, Shape::Block, "CMND"),
        ("unknown", 9, Shape::Block, "NORM"),
    ] {
        s.apply(&[batch("mode_change", vec![vec![v(name), ix.into()]])]);
        assert_eq!((s.mode.as_str(), s.shape()), (name, want));
        assert_eq!(s.mode_word(), word);
    }
}
