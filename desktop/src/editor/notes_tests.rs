//! Tests of `notes`: the buffer list, following a note's lines, rich or raw.

use rmpv::Value;

use super::{Ask, Buffer, Notes};

fn v(s: &str) -> Value {
    Value::from(s)
}

fn bufs(current: i64, list: &[(i64, &str, bool)]) -> Vec<Value> {
    let list = list
        .iter()
        .map(|(nr, path, m)| Value::Array(vec![(*nr).into(), v(path), (*m).into()]))
        .collect();
    vec![current.into(), Value::Array(list)]
}

/// A buffer handle as nvim sends it: EXT type 0 around a msgpack integer.
fn buf(nr: i64) -> Value {
    let mut data = Vec::new();
    rmpv::encode::write_value(&mut data, &nr.into()).unwrap();
    Value::Ext(0, data)
}

fn lines_event(nr: i64, first: i64, last: i64, lines: &[&str]) -> Vec<Value> {
    let lines = lines.iter().map(|l| v(l)).collect();
    vec![
        buf(nr),
        1.into(),
        first.into(),
        last.into(),
        Value::Array(lines),
        false.into(),
    ]
}

#[test]
fn buffer_list_and_attach_once() {
    let mut n = Notes::default();
    let ask = n.notify(
        "valerie_bufs",
        &bufs(2, &[(1, "/a.rs", false), (2, "/n.md", true)]),
    );
    assert_eq!(ask, Some(Ask::Attach(2)));
    let want = Buffer {
        nr: 2,
        path: "/n.md".into(),
        modified: true,
    };
    assert_eq!((n.current, &n.buffers[1]), (2, &want));
    assert_eq!(
        n.notify("valerie_bufs", &bufs(2, &[(2, "/n.md", false)])),
        None
    );
    assert_eq!(
        n.notify("valerie_bufs", &bufs(1, &[(1, "/a.rs", false)])),
        None
    );
}

#[test]
fn line_events_splice_the_text() {
    let cases: Vec<(i64, i64, Vec<&str>, Vec<&str>)> = vec![
        (0, -1, vec!["x"], vec!["x"]),
        (1, 2, vec!["B"], vec!["a", "B", "c"]),
        (1, 1, vec!["new"], vec!["a", "new", "b", "c"]),
        (0, 2, vec![], vec!["c"]),
        (3, 3, vec!["d"], vec!["a", "b", "c", "d"]),
    ];
    for (first, last, new, want) in cases {
        let mut n = Notes::default();
        n.notify("valerie_bufs", &bufs(4, &[(4, "/n.md", false)]));
        n.notify(
            "nvim_buf_lines_event",
            &lines_event(4, 0, -1, &["a", "b", "c"]),
        );
        n.notify("nvim_buf_lines_event", &lines_event(4, first, last, &new));
        let got: Vec<&str> = n.rich().unwrap().iter().map(String::as_str).collect();
        assert_eq!(got, want, "{first}..{last}");
    }
}

#[test]
fn rich_for_notes_unless_raw_or_a_block_selection() {
    let mut n = Notes::default();
    n.notify(
        "valerie_bufs",
        &bufs(1, &[(1, "/a.rs", false), (2, "/n.md", false)]),
    );
    assert!(n.rich().is_none(), "code is never rich");
    n.notify(
        "valerie_bufs",
        &bufs(2, &[(1, "/a.rs", false), (2, "/n.md", false)]),
    );
    let mode = |n: &mut Notes, m: &str| {
        let mut at: Vec<Value> = [3, 9, 1, 1].into_iter().map(Value::from).collect();
        at.extend([v("markdown"), v(m), 2.into(), 5.into()]);
        n.notify("valerie_line", &at);
    };
    let cases = [
        ("n", true, None),
        ("i", true, None),
        ("v", true, Some(((2, 4), false))),
        ("V", true, Some(((2, 4), true))),
        ("\u{16}", false, None),
    ];
    for (m, rich, from) in cases {
        mode(&mut n, m);
        assert_eq!((n.rich().is_some(), n.visual()), (rich, from), "{m}");
    }
    mode(&mut n, "n");
    n.notify("valerie_view", &[v("raw")]);
    assert!(n.rich().is_none());
    n.notify("valerie_view", &[v("rich")]);
    assert!(n.rich().is_some());
}

#[test]
fn cursor_line_of_the_note() {
    let mut n = Notes::default();
    n.notify("valerie_line", &[12.into(), 40.into()]);
    assert_eq!(n.line, (12, 40));
}

#[test]
fn an_opened_note_is_rich_from_disk_until_nvim_has_it() {
    let mut n = Notes::default();
    n.seed("/v/a.md", Some("# A\nfrom disk".into()));
    assert_eq!(n.rich(), Some(&["# A".to_string(), "from disk".into()][..]));
    n.notify("valerie_bufs", &bufs(1, &[(1, "/v/a.md", false)]));
    n.notify(
        "nvim_buf_lines_event",
        &lines_event(1, 0, -1, &["# A", "nvim"]),
    );
    assert_eq!(n.rich(), Some(&["# A".to_string(), "nvim".into()][..]));
    let mut code = Notes::default();
    code.seed("/v/a.rs", Some("fn".into()));
    assert_eq!(code.rich(), None);
}

#[test]
fn a_note_reloaded_from_disk_is_followed_again() {
    let mut n = Notes::default();
    n.notify("valerie_bufs", &bufs(1, &[(1, "/v/a.md", false)]));
    n.notify("nvim_buf_lines_event", &lines_event(1, 0, -1, &["old"]));
    assert_eq!(
        n.notify("nvim_buf_detach_event", &[buf(1)]),
        Some(Ask::Attach(1))
    );
    assert_eq!(n.rich(), Some(&["old".to_string()][..]));
    n.notify("nvim_buf_lines_event", &lines_event(1, 0, -1, &["new"]));
    assert_eq!(n.rich(), Some(&["new".to_string()][..]));
    assert_eq!(n.notify("nvim_buf_detach_event", &[buf(7)]), None);
}

#[test]
fn each_split_shows_its_own_note() {
    let mut n = Notes::default();
    let list = [
        (1, "/v/a.md", false),
        (2, "/v/b.md", false),
        (3, "/x.rs", false),
    ];
    assert_eq!(
        n.notify("valerie_bufs", &bufs(1, &list)),
        Some(Ask::Attach(1))
    );
    let win = |r: i64, c: i64, b: i64| Value::Array(vec![r.into(), c.into(), b.into()]);
    let wins = vec![Value::Array(vec![
        win(0, 0, 1),
        win(0, 41, 2),
        win(20, 0, 3),
    ])];
    assert_eq!(n.notify("valerie_wins", &wins), Some(Ask::Attach(2)));
    assert_eq!(n.notify("valerie_wins", &wins), None, "followed once");
    n.notify("nvim_buf_lines_event", &lines_event(1, 0, -1, &["# A"]));
    n.notify("nvim_buf_lines_event", &lines_event(2, 0, -1, &["# B"]));
    let shown = |n: &Notes, r, c| n.in_split(r, c).map(|(p, _, l)| (p.to_owned(), l.to_vec()));
    assert_eq!(
        shown(&n, 0, 0),
        Some(("/v/a.md".into(), vec!["# A".into()]))
    );
    assert_eq!(
        shown(&n, 0, 41),
        Some(("/v/b.md".into(), vec!["# B".into()]))
    );
    assert_eq!(shown(&n, 20, 0), None, "code shows the grid");
    assert_eq!(shown(&n, 5, 5), None, "no window there");
}
