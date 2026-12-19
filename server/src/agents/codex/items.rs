//! Codex's finished items (a rollout's `item_completed` payloads) as `proto` messages: what the
//! user and agent said, and each command, file change, image view, web search or tool call.

use serde_json::Value;
use valerie_proto::agents::OUTPUT_LINES;
use valerie_proto::{Change, DiffLine, Message, Role, Tool, ToolKind, ToolState};

use crate::agents::diff;

/// One finished item; `None` for reasoning and kinds that show nothing.
pub fn message(item: &Value) -> Option<Message> {
    match item["type"].as_str()? {
        "UserMessage" | "userMessage" => said(Role::User, &item["content"]),
        "AgentMessage" | "agentMessage" => said(Role::Assistant, &item["content"]),
        "CommandExecution" | "commandExecution" => Some(command(item)),
        "FileChange" | "fileChange" => Some(file_change(item)),
        "ImageView" | "imageView" => Some(tool(item, ToolKind::Read, path(&item["path"]))),
        "WebSearch" | "webSearch" | "Extension" => {
            let query = item["query"].as_str().unwrap_or("Web search");
            Some(tool(item, ToolKind::Fetch, query.to_owned()))
        }
        "McpToolCall" | "mcpToolCall" => {
            let name = format!("{}.{}", text(item, "server"), text(item, "tool"));
            Some(tool(item, ToolKind::Other, name))
        }
        _ => None,
    }
}

/// How long a reasoning item took, in ms; 0 for any other line.
pub fn thought_ms(payload: &Value) -> u64 {
    let reasoning = matches!(
        payload["item"]["type"].as_str(),
        Some("Reasoning" | "reasoning")
    );
    let took = |a: &str, b: &str| payload[b].as_u64()?.checked_sub(payload[a].as_u64()?);
    match reasoning {
        true => took("started_at_ms", "completed_at_ms").unwrap_or(0),
        false => 0,
    }
}

fn said(role: Role, content: &Value) -> Option<Message> {
    let parts = content.as_array()?;
    let text: Vec<&str> = parts.iter().filter_map(|p| p["text"].as_str()).collect();
    let text = text.join("\n");
    (!text.trim().is_empty()).then(|| Message::said(role, text.trim()))
}

/// A shell command: read, list and search commands by what Codex parsed them as.
fn command(item: &Value) -> Message {
    let argv: Vec<&str> = item["command"]
        .as_array()
        .map(|a| a.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let shell = argv.len() == 3 && matches!(argv[1], "-lc" | "-c");
    let line = match shell {
        true => argv[2].to_owned(),
        false => item["command"]
            .as_str()
            .map_or(argv.join(" "), str::to_owned),
    };
    let parsed = item["parsed_cmd"].as_array().map(Vec::as_slice);
    let (kind, label) = parsed.map_or((ToolKind::Execute, line.clone()), |p| parsed_as(p, &line));
    let mut message = tool(item, kind, label);
    let failed = item["exit_code"].as_i64().is_some_and(|c| c != 0)
        || matches!(item["status"].as_str(), Some("failed" | "declined"));
    if let Some(tool) = message.tool.as_mut() {
        tool.state = if failed {
            ToolState::Failed
        } else {
            ToolState::Done
        };
        let output = item["aggregated_output"].as_str().unwrap_or("");
        tool.output = output
            .lines()
            .take(OUTPUT_LINES)
            .collect::<Vec<_>>()
            .join("\n");
        if kind == ToolKind::Execute {
            tool.command = line;
        }
    }
    message
}

/// Reads and searches by Codex's own parse; anything else runs as typed.
fn parsed_as(parsed: &[Value], line: &str) -> (ToolKind, String) {
    let all = |kind: &str| !parsed.is_empty() && parsed.iter().all(|p| p["type"] == kind);
    let field = |key: &str| {
        let names: Vec<&str> = parsed.iter().filter_map(|p| p[key].as_str()).collect();
        names.join(", ")
    };
    let or_line = |s: String| if s.is_empty() { line.to_owned() } else { s };
    if all("read") {
        (ToolKind::Read, or_line(field("name")))
    } else if all("search") {
        (ToolKind::Search, or_line(field("query")))
    } else if all("list_files") {
        (ToolKind::Search, or_line(field("path")))
    } else {
        (ToolKind::Execute, line.to_owned())
    }
}

/// Every file of the change, a gap between files: added and deleted files whole, updates by
/// their unified diff.
fn file_change(item: &Value) -> Message {
    let changes = item["changes"].as_object();
    let mut files: Vec<(&String, &Value)> = changes.map(|c| c.iter().collect()).unwrap_or_default();
    // By path: serde_json keeps the file's order when another crate turns on preserve_order.
    files.sort_by(|a, b| a.0.cmp(b.0));
    let mut lines = Vec::new();
    for (i, (_, change)) in files.iter().enumerate() {
        if i > 0 {
            lines.push(diff::line(Change::Gap, ""));
        }
        let content = change["content"].as_str().unwrap_or("");
        match change["type"].as_str() {
            Some("add") => lines.extend(diff::lines("", content)),
            Some("delete") => lines.extend(diff::lines(content, "")),
            _ => lines.extend(unified(change["unified_diff"].as_str().unwrap_or(""))),
        }
    }
    let label = files.first().map_or(String::new(), |(p, _)| path_text(p));
    let mut message = tool(item, ToolKind::Edit, label);
    if let Some(tool) = message.tool.as_mut() {
        tool.diff = Some(diff::capped(lines));
        let failed = matches!(item["status"].as_str(), Some("failed" | "declined"));
        tool.state = if failed {
            ToolState::Failed
        } else {
            ToolState::Done
        };
    }
    message
}

/// A unified diff's body: a hunk header after the first becomes a gap.
fn unified(text: &str) -> Vec<DiffLine> {
    let mut out = Vec::new();
    for l in text.lines() {
        let (change, rest) = match l.split_at_checked(1).unwrap_or(("", "")) {
            ("+", r) if !l.starts_with("+++") => (Change::Added, r),
            ("-", r) if !l.starts_with("---") => (Change::Removed, r),
            (" ", r) => (Change::Same, r),
            _ if l.starts_with("@@") && !out.is_empty() => (Change::Gap, ""),
            _ => continue,
        };
        out.push(diff::line(change, rest));
    }
    out
}

fn tool(item: &Value, kind: ToolKind, label: String) -> Message {
    Message {
        role: Role::Tool,
        text: label
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(200)
            .collect(),
        tool: Some(Tool {
            id: text(item, "id"),
            kind,
            state: ToolState::Done,
            ..Tool::default()
        }),
        ..Message::default()
    }
}

fn text(item: &Value, key: &str) -> String {
    item[key].as_str().unwrap_or("").to_owned()
}

fn path(v: &Value) -> String {
    path_text(v.as_str().unwrap_or(""))
}

/// A path as Codex may write it, as a URI ("file:///a/b") or plain.
fn path_text(p: &str) -> String {
    p.split_once(":///")
        .map_or(p.to_owned(), |(_, rest)| format!("/{rest}"))
}

#[cfg(test)]
#[path = "items_tests.rs"]
mod tests;
