//! Tests of `model`: every change on Home.md's lines, where it finds its line, and its undo.

use valerie_proto::vault::{At, Place, TodoOp};

use super::model::{apply, find, Change, Refused};

const HOME: &str =
    "## Todo\n- [ ] Tea ➕ 2026-12-01\n- [x] Milk ✅ 2026-12-02\n\n## Thoughts\n- a thought\n\n";

fn lines() -> Vec<String> {
    HOME.lines().map(Into::into).collect()
}

fn at(line: usize, raw: &str) -> At {
    At {
        line,
        raw: raw.into(),
    }
}

/// `op` on Home.md's lines leaves these lines at these places.
fn check(cases: Vec<(TodoOp, Vec<(usize, &str)>)>) {
    for (op, want) in cases {
        let done = apply(&lines(), &op).unwrap();
        for (i, raw) in want {
            assert_eq!(done.lines[i], raw, "{op:?}");
        }
    }
}

#[test]
fn edits_make_these_lines() {
    let tea = || at(1, "- [ ] Tea ➕ 2026-12-01");
    let toggle = |at, done| TodoOp::Toggle { at, done };
    check(vec![
        (toggle(tea(), true), vec![(1, "- [x] Tea ➕ 2026-12-01")]),
        (
            toggle(at(2, "- [x] Milk ✅ 2026-12-02"), false),
            vec![(2, "- [ ] Milk")],
        ),
        (
            TodoOp::Reword {
                at: tea(),
                words: "Green tea".into(),
            },
            vec![(1, "- [ ] Green tea ➕ 2026-12-01")],
        ),
    ]);
}

#[test]
fn adds_removes_and_moves_make_these_lines() {
    let tea = || at(1, "- [ ] Tea ➕ 2026-12-01");
    let add = |place, raw: &str| TodoOp::Add {
        place,
        raw: raw.into(),
    };
    let milk = "- [x] Milk ✅ 2026-12-02";
    check(vec![
        (
            add(Place::After(tea()), "- [ ] Bread"),
            vec![(2, "- [ ] Bread"), (3, milk)],
        ),
        (add(Place::End, "- later"), vec![(6, "- later"), (7, "")]),
        (
            add(Place::Top, "# Home"),
            vec![(0, "# Home"), (1, "## Todo")],
        ),
        (TodoOp::Remove { at: tea() }, vec![(1, milk)]),
        (
            TodoOp::Move {
                at: tea(),
                place: Place::After(at(2, milk)),
            },
            vec![(1, milk), (2, "- [ ] Tea ➕ 2026-12-01")],
        ),
    ]);
}

#[test]
fn every_change_undoes() {
    let tea = || at(1, "- [ ] Tea ➕ 2026-12-01");
    let milk = || at(2, "- [x] Milk ✅ 2026-12-02");
    let ops = [
        TodoOp::Toggle {
            at: tea(),
            done: true,
        },
        TodoOp::Toggle {
            at: milk(),
            done: false,
        },
        TodoOp::Reword {
            at: milk(),
            words: "Oat milk".into(),
        },
        TodoOp::Replace {
            at: tea(),
            raw: "- [ ] Coffee".into(),
        },
        TodoOp::Add {
            place: Place::After(tea()),
            raw: "- [ ] Bread".into(),
        },
        TodoOp::Add {
            place: Place::Top,
            raw: "- [ ] Bread".into(),
        },
        TodoOp::Remove { at: tea() },
        TodoOp::Remove {
            at: at(0, "## Todo"),
        },
        TodoOp::Move {
            at: tea(),
            place: Place::End,
        },
        TodoOp::Move {
            at: milk(),
            place: Place::Top,
        },
    ];
    for op in ops {
        let done = apply(&lines(), &op).unwrap();
        assert_ne!(done.lines, lines(), "{op:?} changes something");
        let back = apply(&done.lines, &done.undo).unwrap();
        assert_eq!(back.lines, lines(), "{op:?} then {:?}", done.undo);
    }
}

#[test]
fn a_line_is_found_where_it_went() {
    let l = lines();
    let cases = [
        (at(1, "- [ ] Tea ➕ 2026-12-01"), Some(1), "in its place"),
        (
            at(4, "- [ ] Tea ➕ 2026-12-01"),
            Some(1),
            "moved: the line that says it",
        ),
        (at(1, "- [ ] Tea"), None, "changed meanwhile: gone"),
        (at(9, ""), Some(6), "the nearest of the same"),
    ];
    for (a, want, why) in cases {
        assert_eq!(find(&l, &a), want, "{why}");
    }
}

#[test]
fn what_is_refused() {
    let cases = [
        (
            TodoOp::Toggle {
                at: at(1, "- [ ] Tea"),
                done: true,
            },
            Refused::Gone,
        ),
        (
            TodoOp::Toggle {
                at: at(5, "- a thought"),
                done: true,
            },
            Refused::NotATask,
        ),
        (
            TodoOp::Reword {
                at: at(0, "## Todo"),
                words: "x".into(),
            },
            Refused::NotAListItem,
        ),
        (
            TodoOp::Add {
                place: Place::End,
                raw: "  ".into(),
            },
            Refused::Empty,
        ),
        (
            TodoOp::Add {
                place: Place::End,
                raw: "a\nb".into(),
            },
            Refused::Multiline,
        ),
    ];
    for (op, want) in cases {
        assert_eq!(apply(&lines(), &op).unwrap_err(), want, "{op:?}");
    }
}

#[test]
fn what_each_change_was() {
    let tea = || at(1, "- [ ] Tea ➕ 2026-12-01");
    let change = |op| apply(&lines(), &op).unwrap().change;
    assert_eq!(
        change(TodoOp::Remove { at: tea() }),
        Change::Removed("- [ ] Tea ➕ 2026-12-01".into())
    );
    assert_eq!(
        change(TodoOp::Toggle {
            at: at(2, "- [x] Milk ✅ 2026-12-02"),
            done: true
        }),
        Change::None,
        "ticked already: nothing to write"
    );
    assert_eq!(
        change(TodoOp::Move {
            at: tea(),
            place: Place::Top
        }),
        Change::Moved
    );
}
