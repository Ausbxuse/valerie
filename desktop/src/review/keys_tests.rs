//! The review's cursor over rows and hunks, and reverts asked, confirmed and reported.

use super::*;
use valerie_proto::{Change, Diff, DiffLine};

/// A file of hunks that each remove one line and add two.
fn file(path: &str, hunks: usize) -> File {
    let line = |change| DiffLine {
        change,
        text: "x".into(),
    };
    let hunk = Diff {
        added: 2,
        removed: 1,
        lines: [Change::Removed, Change::Added, Change::Added]
            .map(line)
            .into(),
    };
    File {
        path: path.into(),
        hunks: vec![hunk; hunks],
    }
}

#[test]
fn walks_rows_and_hunks() {
    // rows: /a 0, hunks 1 and 5, a gap 9, /b 10, its hunk 11
    let mut r = Review::new(vec![file("/a", 2), file("/b", 1)]);
    r.fit = 8;
    assert_eq!(r.at, 1, "the first hunk");
    let table = [
        ("k", Out::Draw, 0),
        ("enter", Out::Open((0, 0), 0), 0),
        ("]", Out::Draw, 0),
        ("c", Out::Draw, 1),
        ("]", Out::Draw, 1),
        ("c", Out::Draw, 5),
        ("j", Out::Draw, 6),
        ("enter", Out::Open((0, 1), 0), 6),
        ("ctrl+d", Out::Draw, 10),
        ("ctrl+u", Out::Draw, 6),
        ("pagedown", Out::Draw, 12),
        ("ctrl+b", Out::Draw, 6),
        ("[", Out::Draw, 6),
        ("c", Out::Draw, 5),
        ("G", Out::Draw, 14),
        ("j", Out::Draw, 14),
        ("enter", Out::Open((1, 0), 1), 14),
        ("g", Out::Draw, 14),
        ("a", Out::Send(1, 0), 14),
        ("g", Out::Draw, 14),
        ("g", Out::Draw, 0),
        ("z", Out::Ignored, 0),
        ("escape", Out::Close, 0),
    ];
    for (key, out, at) in table {
        assert_eq!(r.key(key), out, "{key}");
        assert_eq!(r.at, at, "{key}");
    }
    r.key("[");
    r.key("c");
    assert_eq!(r.note.as_deref(), Some("first hunk"));
}

#[test]
fn reverts_after_y_and_says_how_it_went() {
    let mut r = Review::new(vec![file("/r/a", 2), file("/r/b", 1)]);
    assert_eq!(r.key("x"), Out::Draw);
    assert_eq!(r.question().as_deref(), Some("revert this hunk of a? y/n"));
    assert_eq!(r.key("n"), Out::Draw);
    assert_eq!(r.note.as_deref(), Some("kept"));
    r.key("x");
    assert_eq!(r.key("y"), Out::Revert(vec![(0, 0)]));
    r.reverted(vec![((0, 0), Ok(()))]);
    assert_eq!(r.note.as_deref(), Some("hunk reverted"));
    r.key("x");
    assert_eq!(r.note.as_deref(), Some("already reverted"));
    r.key("X");
    let q = "revert the whole turn (2 hunks in 2 files)? y/n";
    assert_eq!(r.question().as_deref(), Some(q));
    assert_eq!(r.key("y"), Out::Revert(vec![(1, 0), (0, 1)]));
    r.reverted(vec![((1, 0), Err("gone".into())), ((0, 1), Ok(()))]);
    let note = "reverted 1 of 2 hunks; not reverted: b: gone";
    assert_eq!(r.note.as_deref(), Some(note));
    assert_eq!(r.pending(), vec![(1, 0)]);
}
