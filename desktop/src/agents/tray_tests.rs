//! Tests of `tray`: the plan line, the edits of the last turn, the model's name.

use super::*;
use valerie_proto::{Diff, Tool};

fn plan(items: &[(PlanState, &str)]) -> Message {
    let plan = items
        .iter()
        .map(|(state, text)| PlanItem {
            state: *state,
            text: (*text).into(),
        })
        .collect();
    let tool = Tool {
        kind: ToolKind::Think,
        plan,
        ..Tool::default()
    };
    Message {
        role: Role::Tool,
        tool: Some(tool),
        ..Message::default()
    }
}

fn edit(path: &str, added: u32, removed: u32) -> Message {
    let tool = Tool {
        kind: ToolKind::Edit,
        diff: Some(Diff {
            added,
            removed,
            lines: Vec::new(),
        }),
        ..Tool::default()
    };
    Message {
        role: Role::Tool,
        text: path.into(),
        tool: Some(tool),
        ..Message::default()
    }
}

#[test]
fn the_plan_line_names_the_current_item() {
    use PlanState::*;
    let items = [
        (Done, "Read"),
        (Active, "Damp the spring"),
        (Pending, "Test"),
    ];
    let cases = [
        (true, &items[..], Some("Current: Damp the spring · 2 left")),
        (false, &items[..], Some("Plan 1/3")),
        (true, &items[..1], Some("All done")),
        (true, &[], None),
    ];
    for (working, items, want) in cases {
        let tray = Tray::of(&[plan(items)], &[], working, "/");
        assert_eq!(tray.plan_line().as_deref(), want);
    }
}

#[test]
fn edits_count_from_the_last_prompt_by_file() {
    let messages = [
        edit("/demo/old.rs", 9, 9),
        Message::said(Role::User, "go"),
        edit("/demo/src/a.rs", 3, 1),
        edit("/demo/src/a.rs", 2, 1),
        edit("/elsewhere/b.rs", 0, 4),
    ];
    let tray = Tray::of(&messages, &["later".into()], true, "/demo");
    let paths: Vec<_> = tray.edits.iter().map(|e| e.path.as_str()).collect();
    assert_eq!(paths, ["src/a.rs", "/elsewhere/b.rs"]);
    assert_eq!(tray.edit_totals(), ("2 files".into(), 5, 6));
    assert!(!tray.is_empty());
    assert!(Tray::of(&messages[..2], &[], true, "/demo").is_empty());
}

#[test]
fn model_ids_read_as_words() {
    let said = |model: &str| Message {
        model: model.into(),
        ..Message::default()
    };
    let cases = [
        ("claude-opus-4-7", Some("Opus 4.7")),
        ("claude-sonnet-4-5-20250929", Some("Sonnet 4.5")),
        ("claude-haiku-4-5", Some("Haiku 4.5")),
    ];
    for (id, want) in cases {
        assert_eq!(model_words(&[said(id), said("")]).as_deref(), want);
    }
    assert_eq!(model_words(&[said("")]), None);
}

#[test]
fn a_file_edited_twice_shows_both_changes_with_a_gap_between() {
    let mut first = edit("/demo/a.rs", 1, 0);
    let line = |change, text: &str| valerie_proto::DiffLine {
        change,
        text: text.into(),
    };
    let diff = |m: &mut Message, l| m.tool.as_mut().unwrap().diff.as_mut().unwrap().lines = l;
    diff(&mut first, vec![line(Change::Added, "one")]);
    let mut second = edit("/demo/a.rs", 0, 1);
    diff(&mut second, vec![line(Change::Removed, "two")]);
    let tray = Tray::of(&[first, second], &[], true, "/demo");
    let d = &tray.edits[0].diff;
    let changes: Vec<_> = d.lines.iter().map(|l| l.change).collect();
    assert_eq!(changes, [Change::Added, Change::Gap, Change::Removed]);
    assert_eq!((d.added, d.removed), (1, 1));
}
