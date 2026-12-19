//! Tests of `shell_out`: which files are followed, and the end shown as the open step's body.

use std::collections::{HashMap, HashSet};

use valerie_proto::agents::{Message, Role, Tool, ToolKind, ToolState};

use super::{show, wanted};
use crate::agents::steps::{Body, rows};

fn shell(id: &str, file: &str) -> Message {
    Message {
        role: Role::Tool,
        text: "Run".into(),
        tool: Some(Tool {
            id: id.into(),
            kind: ToolKind::Execute,
            command: "cargo build".into(),
            state: ToolState::Running,
            output: format!(
                "Command running in background with ID: {id}. Output is being written to: {file}"
            ),
            output_file: file.into(),
            background: true,
            ..Tool::default()
        }),
        ..Message::default()
    }
}

#[test]
fn only_open_shell_steps_follow_their_file() {
    let rows = rows(&[
        shell("a", "/tmp/claude-1/a.output"),
        shell("b", "/tmp/claude-1/b.output"),
    ]);
    let opened: HashSet<String> = ["t:a".to_owned()].into();
    let want: HashSet<String> = ["/tmp/claude-1/a.output".to_owned()].into();
    assert_eq!(wanted(&rows, &opened), want);
    assert!(wanted(&rows, &HashSet::new()).is_empty());
}

#[test]
fn a_files_end_is_the_steps_body_once_it_has_one() {
    let mut rows = rows(&[shell("a", "/tmp/claude-1/a.output")]);
    let mut ends = HashMap::from([("/tmp/claude-1/a.output".to_owned(), "  \n".to_owned())]);
    show(&mut rows, &ends);
    let Body::Step(step) = &rows[0].body else {
        panic!("a step")
    };
    assert!(step.output.starts_with("Command running in background"));
    ends.insert(
        "/tmp/claude-1/a.output".into(),
        "Compiling a\nCompiling b".into(),
    );
    show(&mut rows, &ends);
    let Body::Step(step) = &rows[0].body else {
        panic!("a step")
    };
    assert_eq!(step.body(), ["Compiling a", "Compiling b"]);
}
