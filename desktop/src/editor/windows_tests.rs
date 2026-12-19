//! Tests of `windows`: multigrid events in nvim's shapes, the composed screen, cursor and menu out.

use rmpv::Value;

use super::super::redraw::Screen;
use super::{Place, Windows};

fn v(s: &str) -> Value {
    Value::from(s)
}

fn a(items: Vec<Value>) -> Value {
    Value::Array(items)
}

fn ev(name: &str, args: Vec<Value>) -> Value {
    a(vec![v(name), a(args)])
}

/// A grid `w` x `h` filled with `ch` (on row 0 to `h`).
fn filled(g: u64, w: u64, h: u64, ch: &str) -> Vec<Value> {
    let mut out = vec![ev("grid_resize", vec![g.into(), w.into(), h.into()])];
    for r in 0..h {
        let cell = a(vec![v(ch), 0.into(), w.into()]);
        let args = vec![g.into(), r.into(), 0.into(), a(vec![cell]), false.into()];
        out.push(ev("grid_line", args));
    }
    out
}

fn win_pos(g: u64, row: u64, col: u64, w: u64, h: u64) -> Value {
    let args = vec![
        g.into(),
        1000.into(),
        row.into(),
        col.into(),
        w.into(),
        h.into(),
    ];
    ev("win_pos", args)
}

/// `win_float_pos` as nvim 0.10+ sends it, with the screen cell and `compindex`.
fn float(g: u64, at: (i64, i64), compindex: i64) -> Value {
    let args = vec![
        g.into(),
        1001.into(),
        v("NW"),
        2.into(),
        0.0.into(),
        0.0.into(),
        true.into(),
        50.into(),
        compindex.into(),
        at.0.into(),
        at.1.into(),
    ];
    ev("win_float_pos", args)
}

fn text(s: &Screen) -> String {
    let rows: Vec<String> = (0..s.grid.height).map(|r| s.grid.row_text(r)).collect();
    rows.join("\n")
}

/// `:vsplit` on a 9x3 screen: two 4-wide windows, the separator on grid 1 between them.
fn vsplit() -> Screen {
    let mut s = Screen::default();
    let mut batch = filled(1, 9, 3, "│");
    batch.extend(filled(2, 4, 3, "a"));
    batch.extend(filled(3, 4, 3, "b"));
    batch.push(win_pos(2, 0, 0, 4, 3));
    batch.push(win_pos(3, 0, 5, 4, 3));
    s.apply(&batch);
    s
}

#[test]
fn splits_sit_where_nvim_puts_them() {
    let mut s = vsplit();
    assert_eq!(text(&s), "aaaa│bbbb\naaaa│bbbb\naaaa│bbbb");
    s.apply(&[ev("grid_cursor_goto", vec![3.into(), 2.into(), 1.into()])]);
    assert_eq!(s.cursor, (2, 6));
    // a window grid's own scroll stays inside it
    let scroll = vec![
        3.into(),
        0.into(),
        3.into(),
        0.into(),
        4.into(),
        1.into(),
        0.into(),
    ];
    s.apply(&[ev("grid_scroll", scroll)]);
    assert_eq!(s.grid.row_text(0), "aaaa│bbbb");
}

#[test]
fn a_split_gives_the_cursor_window() {
    let mut s = vsplit();
    let goto = |g: u64| ev("grid_cursor_goto", vec![g.into(), 0.into(), 0.into()]);
    s.apply(&[goto(3)]);
    assert_eq!(s.wins.split().map(|p| (p.col, p.width)), Some((5, 4)));
    s.apply(&[goto(2)]);
    assert_eq!(s.wins.split().map(|p| p.col), Some(0));
    s.apply(&[float(4, (1, 1), 1), goto(4)]);
    assert_eq!(s.wins.split(), None, "a float's cursor");
    s.apply(&[ev("win_close", vec![3.into()]), goto(2)]);
    assert_eq!(s.wins.split(), None, "one window left");
}

#[test]
fn floats_over_splits_in_compindex_order() {
    let mut s = vsplit();
    let mut batch = filled(4, 3, 1, "x");
    batch.extend(filled(5, 2, 1, "y"));
    batch.push(float(5, (1, 3), 2));
    batch.push(float(4, (1, 2), 1));
    s.apply(&batch);
    assert_eq!(s.grid.row_text(1), "aaxyybbbb");
    // hidden, closed or destroyed windows leave the screen
    let cases = [
        ("win_hide", "aaxxxbbbb"),
        ("win_close", "aaxxxbbbb"),
        ("grid_destroy", "aaxxxbbbb"),
    ];
    for (name, row) in cases {
        let mut t = s.clone();
        t.apply(&[ev(name, vec![5.into()])]);
        assert_eq!(t.grid.row_text(1), row, "{name}");
        assert_eq!(t.wins.to_screen(5, 0, 0), None, "{name}");
    }
}

#[test]
fn floats_off_screen_are_cut() {
    let mut s = Screen::default();
    let mut batch = filled(1, 4, 2, ".");
    batch.extend(filled(7, 3, 3, "f"));
    batch.push(float(7, (-1, 2), 1));
    s.apply(&batch);
    assert_eq!(text(&s), "..ff\n..ff");
}

#[test]
fn old_float_pos_from_its_anchor() {
    let mut w = Windows::default();
    w.event(
        "win_pos",
        &[2.into(), 0.into(), 2.into(), 10.into(), 20.into(), 5.into()],
    );
    w.event("grid_resize", &[6.into(), 5.into(), 2.into()]);
    let cases = [("NW", (3, 13)), ("SE", (1, 8)), ("SW", (1, 13))];
    for (anchor, at) in cases {
        let args = [
            6.into(),
            0.into(),
            v(anchor),
            2.into(),
            1.0.into(),
            3.0.into(),
        ];
        w.event("win_float_pos", &args);
        let p = w.places[&6];
        assert_eq!((p.row, p.col), at, "{anchor}");
        assert_eq!((p.width, p.height), (5, 2));
    }
}

#[test]
fn viewport_changes_nothing_drawn() {
    let mut s = vsplit();
    let before = text(&s);
    let args = [2, 1000, 0, 3, 0, 0, 40, 1].map(Value::from).to_vec();
    s.apply(&[ev("win_viewport", args)]);
    assert_eq!(text(&s), before);
    assert_eq!(
        s.wins.places[&2],
        Place {
            row: 0,
            col: 0,
            width: 4,
            height: 3,
            float: None,
            hidden: false
        }
    );
}

#[test]
fn completion_menu_hangs_from_its_window() {
    let mut s = vsplit();
    let item = a(vec![v("word"), v("k"), v(""), v("")]);
    let args = vec![a(vec![item]), 0.into(), 1.into(), 2.into(), 3.into()];
    s.apply(&[ev("popupmenu_show", args)]);
    assert_eq!(s.ext.menu.as_ref().map(|m| m.at), Some((1, 7)));
}
