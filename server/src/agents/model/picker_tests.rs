//! Tests of reading the `/model` picker and the empty input box.

use super::picker::*;

const SHOT: &str = "  Select model
  Switch between Claude models. Applies to this session and future sessions.

    1. Default (recommended)   Opus 4.5 · Most capable
  ❯ 2. Sonnet 4.5 ✔            Fast everyday tasks
    3. Haiku 4.5               Fastest

  ◐ Extra high effort (default) ← → to adjust

  Enter to set as default · s to use this session only · Esc to cancel
";

#[test]
fn the_rows_the_selected_and_the_effort() {
    let p = picker(SHOT).unwrap();
    let labels: Vec<_> = p.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(labels, ["Default (recommended)", "Sonnet 4.5", "Haiku 4.5"]);
    assert_eq!(p.rows[2].description, "Fastest");
    assert_eq!(p.selected, "Sonnet 4.5");
    assert_eq!(p.effort.as_deref(), Some("xhigh"));
}

#[test]
fn no_picker_without_its_hint_or_with_two_selected() {
    assert_eq!(
        picker(&SHOT.replace("s to use this session only", "")),
        None
    );
    assert_eq!(picker(&SHOT.replace("    3.", "  ❯ 3.")), None);
    assert_eq!(picker("hello"), None);
}

#[test]
fn a_box_is_empty_unless_something_is_typed() {
    let rule = "─".repeat(20);
    let shown = |line: &str| format!("work\n{rule}\n{line}\n{rule}\n  ? for shortcuts\n");
    assert!(empty_box(&shown("❯ "), ""));
    assert!(!empty_box(&shown("❯ fix it"), &shown("❯ fix it")));
    let styled = shown("❯ \x1b[2mTry \"refactor\"\x1b[0m");
    assert!(empty_box(&shown("❯ Try \"refactor\""), &styled));
    assert!(!empty_box("❯ \n", ""));
}
