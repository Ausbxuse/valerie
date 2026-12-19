//! Tests of reading Codex items: commands by their parse, file changes as diffs, words said.

use serde_json::json;

use super::*;

#[test]
fn commands_by_what_codex_parsed() {
    let read = json!({"type": "CommandExecution", "id": "exec-1",
        "command": ["/bin/bash", "-lc", "sed -n '1,40p' src/spring.rs"],
        "parsed_cmd": [{"type": "read", "cmd": "sed -n '1,40p' src/spring.rs", "name": "spring.rs", "path": "src/spring.rs"}],
        "status": "completed", "aggregated_output": "pub const DAMPING: f32 = 0.35;\n", "exit_code": 0});
    let m = message(&read).unwrap();
    let tool = m.tool.unwrap();
    assert_eq!(
        (m.text.as_str(), tool.kind, tool.state),
        ("spring.rs", ToolKind::Read, ToolState::Done)
    );
    assert_eq!((tool.id.as_str(), tool.command.as_str()), ("exec-1", ""));

    let failed = json!({"type": "CommandExecution", "id": "exec-2",
        "command": ["/bin/bash", "-lc", "cargo clippy -- -D warnings"],
        "parsed_cmd": [{"type": "unknown", "cmd": "cargo clippy -- -D warnings"}],
        "status": "failed", "aggregated_output": "error: unused variable", "exit_code": 101});
    let m = message(&failed).unwrap();
    let tool = m.tool.unwrap();
    assert_eq!(
        (tool.kind, tool.state),
        (ToolKind::Execute, ToolState::Failed)
    );
    assert_eq!(
        (m.text.as_str(), tool.command.as_str()),
        ("cargo clippy -- -D warnings", "cargo clippy -- -D warnings")
    );
    assert_eq!(tool.output, "error: unused variable");
}

#[test]
fn file_changes_carry_their_diff() {
    let change = json!({"type": "FileChange", "id": "exec-3", "status": "completed", "changes": {
        "/w/src/spring.rs": {"type": "update", "unified_diff": "@@ -1,3 +1,3 @@\n fn step() {\n-    x += v;\n+    v *= 0.65;\n@@ -9 +9 @@\n-a\n+b\n"},
        "/w/notes.md": {"type": "add", "content": "# Notes\nsettles\n"}}});
    let m = message(&change).unwrap();
    let diff = m.tool.unwrap().diff.unwrap();
    assert_eq!(m.text, "/w/notes.md");
    assert_eq!((diff.added, diff.removed), (4, 2));
    let changes: Vec<Change> = diff.lines.iter().map(|l| l.change).collect();
    use Change::*;
    assert_eq!(
        changes,
        [Added, Added, Gap, Same, Removed, Added, Gap, Removed, Added]
    );
}

#[test]
fn said_and_seen() {
    let user = json!({"type": "UserMessage", "id": "u1", "content": [{"type": "text", "text": "Make it settle", "text_elements": []}]});
    assert_eq!(
        message(&user),
        Some(Message::said(Role::User, "Make it settle"))
    );
    let agent = json!({"type": "AgentMessage", "id": "m1", "content": [{"type": "Text", "text": "Done."}], "phase": "final_answer"});
    assert_eq!(message(&agent).unwrap().text, "Done.");
    let image = json!({"type": "ImageView", "id": "exec-4", "path": "file:///w/shot.png"});
    assert_eq!(message(&image).unwrap().text, "/w/shot.png");
    let search = json!({"type": "Extension", "id": "exec-5", "kind": "web.search", "query": "spring damping"});
    assert_eq!(
        message(&search).unwrap().tool.unwrap().kind,
        ToolKind::Fetch
    );
    assert_eq!(message(&json!({"type": "Reasoning", "id": "rs_1"})), None);
    let thought =
        json!({"item": {"type": "Reasoning"}, "started_at_ms": 1000, "completed_at_ms": 3400});
    assert_eq!(thought_ms(&thought), 2400);
}
