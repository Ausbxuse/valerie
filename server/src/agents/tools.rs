//! Claude Code's tool calls and results, as transcript lines show them, turned into `proto` tools:
//! what kind of work each call is, its label ("src/main.rs", "List files"), and its output.

use serde_json::Value;
use valerie_proto::agents::OUTPUT_LINES;
use valerie_proto::{Message, Role, Subagent, Tool, ToolKind, ToolState};

use super::{diff, plan};

/// A `tool_use` block, as a running call.
pub fn call(block: &Value) -> Message {
    let name = block["name"].as_str().unwrap_or("tool");
    let input = &block["input"];
    let text = |key: &str| input[key].as_str().unwrap_or("").to_owned();
    let (kind, label) = match name {
        "Bash" => {
            let described = text("description");
            let label = if described.is_empty() {
                text("command")
            } else {
                described
            };
            (ToolKind::Execute, label)
        }
        "Read" => (ToolKind::Read, text("file_path")),
        "Edit" | "MultiEdit" | "Write" | "NotebookEdit" => {
            let path = if name == "NotebookEdit" {
                text("notebook_path")
            } else {
                text("file_path")
            };
            (ToolKind::Edit, path)
        }
        "Grep" | "Glob" => (ToolKind::Search, text("pattern")),
        "WebFetch" => (ToolKind::Fetch, text("url")),
        "WebSearch" => (ToolKind::Fetch, text("query")),
        "Task" | "Agent" => (ToolKind::Other, text("description")),
        "TodoWrite" => (ToolKind::Think, "Updated the plan".to_owned()),
        _ => (ToolKind::Other, name.to_owned()),
    };
    let command = if kind == ToolKind::Execute {
        text("command")
    } else {
        String::new()
    };
    let label = one_line(if label.is_empty() { name } else { &label });
    let id = block["id"].as_str().unwrap_or("").to_owned();
    let subagent = matches!(name, "Task" | "Agent").then(|| Subagent {
        kind: input["subagent_type"]
            .as_str()
            .unwrap_or("general-purpose")
            .to_owned(),
        running: true,
        steps: Vec::new(),
    });
    let tool = Tool {
        id,
        kind,
        command,
        diff: diff::of(name, input),
        subagent,
        plan: plan::of(input),
        background: name == "Bash" && input["run_in_background"] == true,
        ..Tool::default()
    };
    Message {
        role: Role::Tool,
        text: label,
        tool: Some(tool),
        ..Message::default()
    }
}

/// How Claude Code answers a Bash call it runs in the background.
const BACKGROUND: &str = "Command running in background with ID: ";
/// How it answers one it moved to the background at its timeout ("Command did not complete
/// within its 600s timeout and was moved to the background (ID: by86ijw51). …").
const MOVED: &str = "was moved to the background (ID: ";

/// A `tool_result` block: the call's id, how it ended, and its output.
pub fn result(block: &Value) -> Option<(String, ToolState, String)> {
    let id = block["tool_use_id"].as_str()?.to_owned();
    let state = if block["is_error"] == true {
        ToolState::Failed
    } else {
        ToolState::Done
    };
    let content = &block["content"];
    let text = match content.as_array() {
        Some(parts) => parts
            .iter()
            .filter_map(|p| p["text"].as_str())
            .collect::<Vec<_>>()
            .join("\n"),
        None => content.as_str().unwrap_or("").to_owned(),
    };
    // a background shell runs on until its task notification (`transcript::notified`)
    let state = if text.starts_with(BACKGROUND) || one_line(&text).contains(MOVED) {
        ToolState::Running
    } else {
        state
    };
    let output: Vec<&str> = text.lines().take(OUTPUT_LINES).collect();
    Some((id, state, output.join("\n")))
}

/// Marks each call done or failed by the results that came after it, as a reset shows them.
pub fn settle(messages: &mut [Message], results: &[(String, ToolState, String)]) {
    for (id, state, output) in results {
        let call = messages
            .iter_mut()
            .filter_map(|m| m.tool.as_mut())
            .find(|t| &t.id == id);
        if let Some(tool) = call {
            tool.state = *state;
            tool.background |= *state == ToolState::Running;
            if let Some(file) = valerie_proto::shell::output_file(output) {
                file.clone_into(&mut tool.output_file);
            }
            tool.output.clone_from(output);
            if let Some(subagent) = &mut tool.subagent {
                subagent.running = false;
            }
        }
    }
}

fn one_line(text: &str) -> String {
    text.lines()
        .next()
        .unwrap_or("")
        .chars()
        .take(200)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn calls_get_a_kind_and_a_label() {
        let check = [
            (
                json!({"name":"Bash","input":{"command":"ls\nwc","description":"List files"}}),
                ToolKind::Execute,
                "List files",
            ),
            (
                json!({"name":"Bash","input":{"command":"cargo test\n"}}),
                ToolKind::Execute,
                "cargo test",
            ),
            (
                json!({"name":"Read","input":{"file_path":"/a/b.rs"}}),
                ToolKind::Read,
                "/a/b.rs",
            ),
            (
                json!({"name":"Write","input":{"file_path":"x.md"}}),
                ToolKind::Edit,
                "x.md",
            ),
            (
                json!({"name":"Grep","input":{"pattern":"fn main"}}),
                ToolKind::Search,
                "fn main",
            ),
            (
                json!({"name":"mcp__x__y","input":{}}),
                ToolKind::Other,
                "mcp__x__y",
            ),
        ];
        for (block, kind, label) in check {
            let message = call(&block);
            assert_eq!(
                (message.tool.unwrap().kind, message.text.as_str()),
                (kind, label),
                "{block}"
            );
        }
    }

    #[test]
    fn results_settle_their_calls() {
        let mut messages = vec![call(
            &json!({"id":"t1","name":"Bash","input":{"command":"false"}}),
        )];
        let failed =
            json!({"tool_use_id":"t1","is_error":true,"content":[{"type":"text","text":"exit 1"}]});
        settle(&mut messages, &[result(&failed).unwrap()]);
        let tool = messages[0].tool.as_ref().unwrap();
        assert_eq!(
            (tool.state, tool.output.as_str(), tool.command.as_str()),
            (ToolState::Failed, "exit 1", "false")
        );
    }

    #[test]
    fn a_command_moved_to_the_background_keeps_running() {
        let mut messages = vec![call(
            &json!({"id":"t1","name":"Bash","input":{"command":"cargo test"}}),
        )];
        let moved = json!({"tool_use_id":"t1","is_error":false,"content":"Command did not \
            complete within its 600s timeout and was moved to the background (ID: by86ijw51). \
            Output is being written to: /tmp/claude-1000/-p/s1/tasks/by86ijw51.output."});
        settle(&mut messages, &[result(&moved).unwrap()]);
        let tool = messages[0].tool.as_ref().unwrap();
        assert_eq!((tool.state, tool.background), (ToolState::Running, true));
        let file = "/tmp/claude-1000/-p/s1/tasks/by86ijw51.output";
        assert_eq!(tool.output_file, file);
        let note = (
            "t1".to_owned(),
            ToolState::Done,
            "Background command completed".to_owned(),
        );
        settle(&mut messages, &[note]);
        assert_eq!(messages[0].tool.as_ref().unwrap().output_file, file);
    }
}
