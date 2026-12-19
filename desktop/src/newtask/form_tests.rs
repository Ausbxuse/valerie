//! Tests of `form`: the query narrows the projects, Tab walks the fields, Enter asks for the
//! task then starts it, the agent cycles or jumps by letter.

use super::*;

fn form() -> Form {
    let dirs = [
        "/h/src/public/valerie/",
        "/h/src/public/nix-config",
        "/h/Research/zoom",
    ];
    let mut f = Form::new(vec![dirs[0].into()]);
    f.add(dirs.iter().map(|d| d.to_string()).collect());
    f
}

fn type_all(f: &mut Form, text: &str) {
    for c in text.chars() {
        f.type_text(&c.to_string());
    }
}

#[test]
fn projects_are_listed_once_preferred_first() {
    let f = form();
    let want = [
        "/h/src/public/valerie",
        "/h/src/public/nix-config",
        "/h/Research/zoom",
    ];
    assert_eq!(f.projects, want);
    assert_eq!(f.project(), Some("/h/src/public/valerie"));
}

#[test]
fn the_query_narrows_by_letters_in_order() {
    let mut f = form();
    type_all(&mut f, "nxc");
    assert_eq!(f.project(), Some("/h/src/public/nix-config"));
    assert_eq!(f.matches.len(), 1);
    f.key("backspace", false, false);
    f.key("w", true, false);
    assert_eq!(f.matches.len(), 3);
    type_all(&mut f, "zzz");
    assert_eq!((f.project(), f.task()), (None, None));
}

#[test]
fn enter_asks_for_the_task_then_starts_it() {
    let mut f = form();
    assert_eq!(f.key("down", false, false), Out::Changed);
    assert_eq!(f.key("enter", false, false), Out::Changed);
    assert_eq!(f.field, Field::Prompt);
    type_all(&mut f, "fix it");
    assert_eq!(f.query.text, "", "typing went to the prompt");
    assert_eq!(f.key("enter", false, false), Out::Launch);
    let task = f.task().unwrap();
    assert_eq!(task.cwd, "/h/src/public/nix-config");
    assert_eq!(
        (task.runtime, task.prompt.as_str()),
        (Runtime::Claude, "fix it")
    );
    assert_eq!(f.key("escape", false, false), Out::Close);
}

#[test]
fn tab_walks_the_fields_and_the_agent_cycles_or_jumps() {
    let mut f = form();
    f.key("tab", false, false);
    assert_eq!(f.field, Field::Agent);
    for (key, want) in [
        ("l", Runtime::Codex),
        ("space", Runtime::Claude),
        ("h", Runtime::Codex),
    ] {
        assert_eq!(f.key(key, false, false), Out::Changed);
        assert_eq!(f.runtime, want, "{key}");
    }
    f.key("c", false, false);
    assert_eq!(f.runtime, Runtime::Claude);
    assert_eq!(f.key("q", false, false), Out::Ignored);
    f.key("tab", false, false);
    assert_eq!(f.field, Field::Prompt);
    f.key("tab", false, true);
    f.key("tab", false, true);
    assert_eq!(f.field, Field::Project);
    assert_eq!(
        f.key("a", false, false),
        Out::Ignored,
        "the input handler types it"
    );
}

#[test]
fn a_typed_line_break_stays_on_one_line() {
    let mut f = form();
    f.key("enter", false, false);
    f.type_text("one\ntwo");
    assert_eq!(f.prompt.text, "one two");
}

#[test]
fn a_started_task_is_not_started_twice() {
    let mut f = form();
    f.key("enter", false, false);
    f.type_text("fix it");
    assert_eq!(f.key("enter", false, false), Out::Launch);
    f.started();
    assert!(f.task().is_none());
    assert_eq!(f.key("enter", false, false), Out::Changed);
    assert_eq!(f.field, Field::Prompt);
}
