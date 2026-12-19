//! Claude Code's task notifications: a background shell's or subagent's end, as the result of
//! the call that started it. Every notification is first queued (a queue-operation `enqueue`
//! line whose content is `<task-notification>…<tool-use-id>…<status>…<summary>…`).

use serde_json::Value;
use valerie_proto::ToolState;

use super::transcript::Entry;

/// The call a notification line ends, how ("completed", else failed or killed), and its summary.
pub fn ended(line: &Value) -> Option<Entry> {
    if line["operation"] != "enqueue" {
        return None;
    }
    let text = line["content"]
        .as_str()?
        .strip_prefix("<task-notification>")?;
    let id = tag(text, "tool-use-id")?;
    let state = match tag(text, "status")? {
        "completed" => ToolState::Done,
        _ => ToolState::Failed,
    };
    let summary = tag(text, "summary").unwrap_or_default();
    Some(Entry::Result(id.to_owned(), state, summary.to_owned()))
}

/// The text between `<name>` and `</name>`.
fn tag<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let start = text.find(&format!("<{name}>"))? + name.len() + 2;
    let len = text[start..].find(&format!("</{name}>"))?;
    Some(&text[start..start + len])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::tools;
    use crate::agents::transcript::{conversation, Tail};
    use serde_json::json;

    /// Real line shapes: the call, its "running in background" result, the queued notification.
    #[test]
    fn a_background_shell_runs_until_its_notification() {
        let call = json!({"type":"assistant","message":{"content":[{"type":"tool_use",
            "id":"toolu_1","name":"Bash","input":{"command":"cargo test",
            "description":"Run the tests","run_in_background":true}}]}});
        let started = json!({"type":"user","message":{"content":[{"type":"tool_result",
            "tool_use_id":"toolu_1","is_error":false,"content":"Command running in background \
            with ID: br27jpnzz. Output is being written to: /tmp/x/tasks/br27jpnzz.output."}]},
            "toolUseResult":{"backgroundTaskId":"br27jpnzz"}});
        let note = "<task-notification>\n<task-id>br27jpnzz</task-id>\n<tool-use-id>toolu_1\
            </tool-use-id>\n<output-file>/tmp/x</output-file>\n<status>completed</status>\n\
            <summary>Background command \"Run the tests\" completed (exit code 0)</summary>\n\
            </task-notification>";
        let queued = json!({"type":"queue-operation","operation":"enqueue","content":note});
        let lines = |ls: &[&Value]| ls.iter().map(|l| format!("{l}\n")).collect::<String>();
        let shell = |ls: &[&Value]| {
            let (_, entries) = Tail::whole(lines(ls).as_bytes());
            conversation(entries)[0].tool.clone().unwrap()
        };
        let running = shell(&[&call, &started]);
        assert!(running.background);
        assert_eq!(running.state, ToolState::Running);
        let done = shell(&[&call, &started, &queued]);
        assert_eq!(done.state, ToolState::Done);
        assert!(done.output.ends_with("completed (exit code 0)"));
        let killed = json!({"type":"queue-operation","operation":"enqueue",
            "content":note.replace("completed</status>", "killed</status>")});
        assert_eq!(shell(&[&call, &started, &killed]).state, ToolState::Failed);
        let plain = tools::call(&json!({"name":"Bash","input":{"command":"ls"}}));
        assert!(!plain.tool.unwrap().background);
    }
}
