//! The screen walk, for an agent whose transcript can't be found: the conversation read off its tmux pane as iter-864's hub read it (screen_reader.py): your prompts (❯), its replies and tool steps (●), without the spinners, status bars, input box and shell.
//!
//! API: `conversation(screen) -> Vec<Message>`.

use valerie_proto::{Message, Role, Tool, ToolKind, ToolState};

/// The pane's messages, oldest first.
pub fn conversation(screen: &str) -> Vec<Message> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let mut out: Vec<(Role, Vec<String>)> = Vec::new();
    let (mut open, mut fence, mut recap, mut prev) = (false, false, false, "");
    for line in &lines[..input_box(&lines)] {
        let t = line.trim();
        if t.starts_with('※') || t.starts_with("↳ Recap:") {
            recap = true;
            continue;
        }
        if recap && marker(line).is_none() && prompt(line).is_none() {
            continue;
        }
        recap = false;
        let ticks = ["```", "~~~"].iter().any(|f| t.starts_with(f));
        fence ^= ticks;
        if (fence || ticks) && open {
            push_line(&mut out, line);
            continue;
        }
        if chrome(t) {
            prev = if t.is_empty() { prev } else { t };
            continue;
        }
        if let Some(text) = marker(line) {
            let role = if is_tool(text) {
                Role::Tool
            } else {
                Role::Assistant
            };
            out.push((role, vec![text.to_owned()]));
            open = true;
        } else if let Some(text) = prompt(line) {
            let text = text.trim();
            let starting = ["claude", "codex"]
                .iter()
                .any(|p| text == *p || text.starts_with(&format!("{p} ")));
            open = !(shell_path(prev) || starting);
            if open {
                out.push((Role::User, vec![text.to_owned()]));
            }
        } else if open {
            push_line(&mut out, line);
        }
        if !t.is_empty() {
            prev = t;
        }
    }
    out.into_iter().filter_map(|(r, l)| message(r, l)).collect()
}

/// Where the input box at the pane's foot starts: the last prompt line with no reply under it.
fn input_box(lines: &[&str]) -> usize {
    let last = lines
        .iter()
        .rposition(|l| prompt(l).is_some() || matches!(l.trim(), "❯" | "›"));
    match last {
        Some(i) if !lines[i + 1..].iter().any(|l| marker(l).is_some()) => i,
        _ => lines.len(),
    }
}

/// A block's next line, its two-space indent taken off.
fn push_line(out: &mut [(Role, Vec<String>)], line: &str) {
    if let Some((_, lines)) = out.last_mut() {
        lines.push(line.strip_prefix("  ").unwrap_or(line).to_owned());
    }
}

fn marker(line: &str) -> Option<&str> {
    ["● ", "⏺ ", "• "].iter().find_map(|m| line.strip_prefix(m))
}

fn prompt(line: &str) -> Option<&str> {
    ["❯ ", "› "].iter().find_map(|m| line.strip_prefix(m))
}

/// "~/src/valerie" or "/tmp on main": a shell's prompt line, so the next `❯` is the shell's.
fn shell_path(t: &str) -> bool {
    let t = t.trim_start_matches(|c: char| !c.is_ascii() && c != '~' && c != '/');
    let t = t.trim_start();
    let path = t.split(" on ").next().unwrap_or("");
    matches!(path.chars().next(), Some('~' | '/')) && !path.contains(char::is_whitespace)
}

/// Tool steps as Claude Code and Codex print them ("Bash(ls)", "Read 3 files", "Ran cargo").
fn is_tool(text: &str) -> bool {
    const CALLS: [&str; 13] = [
        "Bash(",
        "Read(",
        "Write(",
        "Edit(",
        "Update(",
        "Grep(",
        "Glob(",
        "WebSearch(",
        "WebFetch(",
        "Task(",
        "Agent(",
        "MultiEdit(",
        "NotebookEdit(",
    ];
    const DONE: [&str; 9] = [
        "Ran ",
        "Edited ",
        "Called ",
        "Wrote ",
        "Searched ",
        "Explored",
        "Waited",
        "Read ",
        "Failed (exit ",
    ];
    CALLS.iter().chain(&DONE).any(|p| text.starts_with(p))
}

/// The spinner, the finished-turn line, the status bars and hints, rules: not conversation.
fn chrome(t: &str) -> bool {
    const HINTS: [&str; 8] = [
        "? for shortcuts",
        "esc to interrupt",
        "auto mode on",
        "accept edits on",
        "bypass permissions on",
        "plan mode on",
        "shift+tab to cycle",
        "for agents",
    ];
    let rule = t.chars().count() >= 8 && t.chars().all(|c| matches!(c, '─' | '━' | '╌'));
    rule || t.starts_with("Worked for ")
        || HINTS.iter().any(|h| t.to_lowercase().contains(h))
        || spinner(t)
}

/// "✶ Deciphering… (41s · thinking)", "✻ Cooked for 3m 2s": the agent's activity line.
fn spinner(t: &str) -> bool {
    let mut chars = t.chars();
    let Some(c) = chars.next() else { return false };
    let rest = chars.as_str();
    "✽✶✢·*✻✳✺".contains(c)
        && rest.starts_with(' ')
        && (rest.contains('…') || rest.split_whitespace().nth(1) == Some("for"))
}

/// A block as a message: a tool step's first line is its label and the rest (under `⎿`) its
/// output; a drawn box keeps its columns in a code block.
fn message(role: Role, lines: Vec<String>) -> Option<Message> {
    let body = tidy(&lines);
    if body.trim().is_empty() {
        return None;
    }
    if role != Role::Tool {
        return Some(Message::said(role, body));
    }
    let label = lines[0].clone();
    let (name, args) = label.split_once('(').unwrap_or((&label, ""));
    let args = args.strip_suffix(')').unwrap_or(args);
    let kind = match name {
        "Bash" | "Ran" => ToolKind::Execute,
        "Read" => ToolKind::Read,
        "Edit" | "Update" | "Write" | "MultiEdit" | "Edited" | "Wrote" => ToolKind::Edit,
        "Grep" | "Glob" | "Searched" | "Explored" => ToolKind::Search,
        "WebFetch" | "WebSearch" => ToolKind::Fetch,
        _ => ToolKind::Other,
    };
    let output: Vec<&str> = lines[1..]
        .iter()
        .map(|l| l.trim_start().trim_start_matches('⎿').trim_start())
        .collect();
    let tool = Tool {
        kind,
        command: if name == "Bash" {
            args.to_owned()
        } else {
            String::new()
        },
        state: ToolState::Done,
        output: output.join("\n").trim().to_owned(),
        ..Tool::default()
    };
    let text = if args.is_empty() {
        label.clone()
    } else {
        args.to_owned()
    };
    Some(Message {
        tool: Some(tool),
        ..Message::said(Role::Tool, text)
    })
}

/// A block's lines as Markdown: a drawn box in a code block, `⎿` results indented as code.
fn tidy(lines: &[String]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut boxed = false;
    for line in lines {
        let is_box = line.trim_start().starts_with([
            '│', '┃', '┌', '┏', '╭', '╰', '└', '├', '┤', '┬', '┴', '┼', '─', '━', '╮', '╯',
        ]);
        if is_box != boxed {
            out.push("```".into());
            boxed = is_box;
        }
        match line.trim_start().strip_prefix('⎿') {
            Some(rest) if !boxed => out.push(format!("    {}", rest.trim_start())),
            _ => out.push(line.clone()),
        }
    }
    if boxed {
        out.push("```".into());
    }
    out.join("\n").trim_matches('\n').to_owned()
}

#[cfg(test)]
#[path = "screen_walk_tests.rs"]
mod tests;
