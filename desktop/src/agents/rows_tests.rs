//! Tests of `rows`: the gaps between rows (a sent bubble's copy row counts toward the gap under it).

use valerie_proto::agents::{Message, Role, Tool, ToolKind, ToolState};

use super::gap;
use crate::agents::steps::rows;
use crate::theme::size::{COPY_ROW, GAP_AFTER_USER, GAP_PROSE, GAP_TO_USER};

#[test]
fn gaps_between_rows() {
    let tool = |id: &str, state| Message {
        role: Role::Tool,
        text: "Read a".into(),
        tool: Some(Tool {
            id: id.into(),
            kind: ToolKind::Read,
            command: String::new(),
            state,
            ..Tool::default()
        }),
        ..Message::default()
    };
    let messages = [
        Message::said(Role::User, "hi"),
        Message::said(Role::Assistant, "ok"),
        tool("1", ToolState::Running),
        tool("2", ToolState::Failed),
        Message::said(Role::Assistant, "done"),
        Message::said(Role::User, "next"),
        tool("3", ToolState::Done),
    ];
    let rows = rows(&messages);
    let got: Vec<f32> = rows
        .iter()
        .enumerate()
        .map(|(i, r)| gap(i.checked_sub(1).map(|p| &rows[p]), r))
        .collect();
    let under = GAP_AFTER_USER() - COPY_ROW();
    // the foot of the answered "done" (iter-864) sits between it and "next"
    let want = [
        0.0,
        under,
        GAP_PROSE(),
        0.0,
        GAP_PROSE(),
        GAP_PROSE(),
        GAP_TO_USER(),
        under,
    ];
    assert_eq!(got, want);
}
