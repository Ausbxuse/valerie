//! Tests of `state`: keys to requests, the selection through new lists, typing a line.

use valerie_proto::vault::{At, LineKind, Place, TodoLine, TodoOp, Version};

use super::state::{Do, Todos};
use crate::agents::composer::Key;

fn line(raw: &str) -> TodoLine {
    let (kind, done, text) = match raw {
        r if r.starts_with("- [ ] ") => (LineKind::Todo, Some(false), &r[6..]),
        r if r.starts_with("- [x] ") => (LineKind::Todo, Some(true), &r[6..]),
        r if r.starts_with("## ") => (LineKind::Heading, None, &r[3..]),
        r if r.starts_with("- ") => (LineKind::Note, None, &r[2..]),
        r => (LineKind::Blank, None, r),
    };
    TodoLine {
        raw: raw.into(),
        kind,
        depth: 0,
        text: text.into(),
        done,
        done_on: None,
    }
}

fn todos(raws: &[&str]) -> Todos {
    let mut t = Todos::default();
    t.apply(raws.iter().map(|r| line(r)).collect());
    t
}

const HOME: [&str; 6] = [
    "## Todo",
    "- [ ] Tea",
    "- [x] Milk",
    "",
    "## Thoughts",
    "- a thought",
];

fn at(line: usize, raw: &str) -> At {
    At {
        line,
        raw: raw.into(),
    }
}

fn keys(t: &mut Todos, keys: &str) -> Do {
    let mut last = Do::None;
    for k in keys.split(' ') {
        let (shift, k) = match k.strip_prefix('S') {
            Some(k) if !k.is_empty() => (true, k.to_lowercase()),
            _ => (false, k.to_string()),
        };
        last = t.key(&k, shift);
    }
    last
}

#[test]
fn keys_make_these_changes() {
    let send = |op| Do::Send { op, undoable: true };
    let cases = [
        (
            "x",
            send(TodoOp::Toggle {
                at: at(1, "- [ ] Tea"),
                done: true,
            }),
        ),
        (
            "j x",
            send(TodoOp::Toggle {
                at: at(2, "- [x] Milk"),
                done: false,
            }),
        ),
        ("j j j x", Do::None),
        (
            "j d d",
            send(TodoOp::Remove {
                at: at(2, "- [x] Milk"),
            }),
        ),
        ("d j", Do::None),
        (
            "Sg d d",
            send(TodoOp::Remove {
                at: at(5, "- a thought"),
            }),
        ),
        (
            "Sg g g x",
            send(TodoOp::Toggle {
                at: at(1, "- [ ] Tea"),
                done: true,
            }),
        ),
        ("u", Do::None),
        ("Sh", Do::History),
    ];
    for (typed, want) in cases {
        let mut t = todos(&HOME);
        assert_eq!(keys(&mut t, typed), want, "{typed}");
    }
}

#[test]
fn the_selection_stays_on_its_line() {
    let mut t = todos(&HOME);
    keys(&mut t, "j");
    t.apply(
        ["- [ ] New", "## Todo", "- [ ] Tea", "- [x] Milk"]
            .iter()
            .map(|r| line(r))
            .collect(),
    );
    assert_eq!(t.selected(), Some(3), "Milk, moved down a line");
    t.apply(
        ["- [ ] New", "## Todo", "- [ ] Tea"]
            .iter()
            .map(|r| line(r))
            .collect(),
    );
    assert_eq!(t.selected(), Some(2), "gone: the row in its place");
}

#[test]
fn typing_a_line() {
    let mut t = todos(&HOME);
    keys(&mut t, "o");
    t.edit.as_mut().unwrap().draft.key(Key::Char("Bread  now"));
    let add = TodoOp::Add {
        place: Place::After(at(1, "- [ ] Tea")),
        raw: "- [ ] Bread now".into(),
    };
    assert_eq!(
        t.save(),
        Do::Send {
            op: add,
            undoable: true
        }
    );

    keys(&mut t, "Sg o");
    t.edit.as_mut().unwrap().draft.key(Key::Char("later"));
    let note = TodoOp::Add {
        place: Place::After(at(5, "- a thought")),
        raw: "- later".into(),
    };
    assert_eq!(
        t.save(),
        Do::Send {
            op: note,
            undoable: true
        },
        "under a thought: a thought"
    );

    keys(&mut t, "g g i");
    assert_eq!(t.edit.as_ref().unwrap().draft.text, "Tea");
    assert_eq!(t.save(), Do::None, "the same words: nothing to send");
    keys(&mut t, "i");
    t.edit.as_mut().unwrap().draft.key(Key::Char("!"));
    let reword = TodoOp::Reword {
        at: at(1, "- [ ] Tea"),
        words: "Tea!".into(),
    };
    assert_eq!(
        t.save(),
        Do::Send {
            op: reword,
            undoable: true
        }
    );
    keys(&mut t, "o");
    assert_eq!(t.save(), Do::None, "nothing typed: nothing added");
}

#[test]
fn undo_sends_what_the_server_said_undoes() {
    let mut t = todos(&HOME);
    let undo = TodoOp::Remove {
        at: at(2, "- [ ] Bread"),
    };
    t.sent(undo.clone(), true);
    assert_eq!(
        t.sel,
        Some(at(2, "- [ ] Bread")),
        "the added line is selected"
    );
    assert_eq!(
        keys(&mut t, "u"),
        Do::Send {
            op: undo,
            undoable: false
        }
    );
    assert_eq!(keys(&mut t, "u"), Do::None, "an undo is not undone");
}

#[test]
fn history_keys() {
    let mut t = todos(&HOME);
    keys(&mut t, "Sh");
    let v = |n: &str| Version {
        name: n.into(),
        summary: String::new(),
    };
    t.versions(vec![v("b.md"), v("a.md")]);
    assert_eq!(keys(&mut t, "j j enter"), Do::Restore("a.md".into()));
    assert!(t.history.is_none());
    keys(&mut t, "Sh");
    assert_eq!(keys(&mut t, "escape"), Do::None);
    assert!(t.history.is_none());
}

#[test]
fn every_key_moves_or_starts_as_before() {
    let line_of = |t: &Todos| t.selected();
    let mut t = todos(&HOME);
    let moves = [
        ("j", 2),
        ("down", 5),
        ("k", 2),
        ("up", 1),
        ("Sg", 5),
        ("g g", 1),
        ("Sj", 1),
        ("G", 1),
    ];
    for (typed, want) in moves {
        keys(&mut t, typed);
        assert_eq!(line_of(&t), Some(want), "{typed}");
    }
    let toggle = |done| Do::Send {
        op: TodoOp::Toggle {
            at: at(1, "- [ ] Tea"),
            done,
        },
        undoable: true,
    };
    assert_eq!(keys(&mut t, "space"), toggle(true));
    assert_eq!(keys(&mut t, "Sx"), Do::None, "shift+x is nothing");
    for typed in ["i", "a", "enter"] {
        let mut t = todos(&HOME);
        keys(&mut t, typed);
        let e = t.edit.as_ref().expect(typed);
        assert_eq!(
            (e.line.clone(), e.draft.text.as_str()),
            (Some(at(1, "- [ ] Tea")), "Tea")
        );
    }
    let mut empty = todos(&[]);
    keys(&mut empty, "i");
    assert!(empty.edit.is_none(), "i with no row selected");
    keys(&mut empty, "o");
    assert!(empty.edit.as_ref().is_some_and(|e| e.after.is_none()));
    let mut t = todos(&HOME);
    keys(&mut t, "Sg o");
    assert!(t.edit.as_ref().is_some_and(|e| e.note), "o after a thought");
    let mut t = todos(&HOME);
    let remove = TodoOp::Remove {
        at: at(1, "- [ ] Tea"),
    };
    let want = Do::Send {
        op: remove,
        undoable: true,
    };
    assert_eq!(keys(&mut t, "g d d"), want, "the first d ends the g");
}

#[test]
fn history_moves_and_leaves() {
    let v = |n: &str| Version {
        name: n.into(),
        summary: String::new(),
    };
    for leave in ["q", "h", "escape"] {
        let mut t = todos(&HOME);
        keys(&mut t, "Sh");
        t.versions(vec![v("c.md"), v("b.md"), v("a.md")]);
        keys(&mut t, "j down down k");
        assert_eq!(t.history.as_ref().map(|h| h.sel), Some(1));
        keys(&mut t, "up up x");
        assert_eq!(t.history.as_ref().map(|h| h.sel), Some(0));
        keys(&mut t, leave);
        assert!(t.history.is_none(), "{leave}");
    }
    let mut t = todos(&HOME);
    keys(&mut t, "Sh");
    assert_eq!(keys(&mut t, "enter"), Do::None, "enter with no versions");
    assert!(t.history.is_none());
}
