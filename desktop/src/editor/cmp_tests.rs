//! The completion state's tests: cmp.lua's payload read into the menu, docs and signature, an empty one closing them, the menu's first row following the selection.

use super::*;

fn arr(v: Vec<Value>) -> Value {
    Value::Array(v)
}

fn map(v: Vec<(&str, Value)>) -> Value {
    Value::Map(v.into_iter().map(|(k, v)| (k.into(), v)).collect())
}

fn items_of(n: usize) -> Value {
    let one = |i: usize| {
        let label = format!("item{i}");
        arr(vec![
            label.into(),
            "Function".into(),
            "".into(),
            false.into(),
            arr(vec![]),
        ])
    };
    arr((0..n).map(one).collect())
}

fn menu_msg(n: usize, selected: i64) -> Vec<Value> {
    let m = map(vec![
        ("items", items_of(n)),
        ("selected", selected.into()),
        ("cmdline", false.into()),
        ("row", 4.into()),
        ("col", 7.into()),
    ]);
    vec![map(vec![("menu", m)])]
}

#[test]
fn reads_the_menu_docs_and_signature() {
    let item = arr(vec![
        "println!".into(),
        "Snippet".into(),
        "macro".into(),
        true.into(),
        arr(vec![0.into(), 1.into()]),
    ]);
    let menu = map(vec![
        ("items", arr(vec![item])),
        ("selected", 1.into()),
        ("cmdline", false.into()),
        ("row", 2.into()),
        ("col", 5.into()),
    ]);
    let span = arr(vec![
        0.into(),
        0.into(),
        2.into(),
        0xff00ff.into(),
        true.into(),
        false.into(),
    ]);
    let docs = map(vec![
        (
            "lines",
            arr(vec!["fn x()".into(), "".into(), "Prints.".into()]),
        ),
        ("spans", arr(vec![span])),
        ("sep", 1.into()),
        ("code", arr(vec![0.into()])),
        ("top", 0.into()),
    ]);
    let sig = map(vec![
        ("lines", arr(vec!["f(a, b)".into()])),
        ("row", 3.into()),
        ("col", 9.into()),
    ]);
    let mut c = Cmp::default();
    let msg = map(vec![("menu", menu), ("docs", docs), ("sig", sig)]);
    assert!(c.notify("valerie_cmp", &[msg]));
    let m = c.menu.as_ref().unwrap();
    assert_eq!((m.selected, m.cell, m.cmdline), (Some(0), (2, 5), false));
    let it = &m.items[0];
    assert_eq!(
        (it.label.as_str(), it.kind.as_str()),
        ("println!", "Snippet")
    );
    assert_eq!((it.detail.as_str(), it.deprecated), ("macro", true));
    assert_eq!(it.matched, [0, 1]);
    let d = c.docs.as_ref().unwrap();
    assert_eq!(
        (d.sep, d.code.as_slice(), d.lines.len()),
        (Some(1), &[0][..], 3)
    );
    assert_eq!(d.spans[0].fg, Some(0xff00ff));
    assert_eq!(c.sig.as_ref().unwrap().1, (3, 9));
}

#[test]
fn an_empty_payload_closes_everything() {
    let mut c = Cmp::default();
    c.notify("valerie_cmp", &menu_msg(3, 0));
    assert!(c.menu.is_some());
    assert!(c.notify("valerie_cmp", &[arr(vec![])]));
    assert_eq!(c, Cmp::default());
    assert!(!c.notify("valerie_cmp", &[arr(vec![])]));
    assert!(!c.notify("valerie_line", &menu_msg(3, 0)));
}

#[test]
fn the_selection_stays_in_view() {
    let mut c = Cmp::default();
    c.notify("valerie_cmp", &menu_msg(30, 1));
    assert_eq!(c.top, 0);
    // selections are 1-based on the wire: the 14th is row 13
    c.notify("valerie_cmp", &menu_msg(30, 14));
    assert_eq!(c.top, 13 + 1 - MENU_ROWS);
    c.notify("valerie_cmp", &menu_msg(30, 3));
    assert_eq!(c.top, 2);
    c.notify("valerie_cmp", &menu_msg(30, 30));
    assert_eq!(c.top, 30 - MENU_ROWS);
    // a new list starts at its top
    c.notify("valerie_cmp", &menu_msg(12, 0));
    assert_eq!(c.top, 0);
}

#[test]
fn first_row_table() {
    for (top, sel, len, want) in [
        (0, None, 3, 0),
        (0, Some(9), 20, 0),
        (0, Some(10), 20, 1),
        (5, Some(2), 20, 2),
        (15, None, 12, 2),
    ] {
        assert_eq!(first_row(top, sel, len), want, "{top} {sel:?} {len}");
    }
}
