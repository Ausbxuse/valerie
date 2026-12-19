//! The question on an agent's screen: Claude Code's permission prompts and numbered menus,
//! read from `tmux capture-pane` text into an `Ask` (heading, detail, numbered choices, the
//! highlighted one). The input box under it, a box's edges and the key hints are not part of it.

use valerie_proto::agents::SUBMIT;
use valerie_proto::{Ask, Choice};

/// At most this many lines above the first choice belong to the question.
const ABOVE: usize = 14;
/// The title of a question the agent asks the user (AskUserQuestion, known by its free-text
/// row), as iter-864's hub put it; the question goes under it.
pub const ASKED: &str = "Waiting for your answer";

/// The question at the bottom of this screen; `None` when it shows no numbered choices.
pub fn read(screen: &str) -> Option<Ask> {
    let lines: Vec<String> = screen.lines().map(unboxed).collect();
    let end = input_box(&lines);
    let body = &lines[..end];
    let last = body.iter().rposition(|l| option(l).is_some())?;
    let first = (0..=last)
        .rev()
        .find(|&i| option(&body[i]).is_some_and(|(_, n, _)| n == 1))?;
    let (mut choices, mut selected) = choices(&body[first..=last]);
    submit(&body[first..=last], &mut choices, &mut selected);
    let mut above = question(&body[..first]);
    if above.is_empty() {
        return None;
    }
    if choices.iter().any(|c| c.typed) {
        above.insert(0, ASKED.to_owned());
    }
    let title = above.remove(0);
    let command = if title == "Bash command" && !above.is_empty() {
        above.remove(0)
    } else {
        String::new()
    };
    Some(Ask {
        title,
        detail: above,
        command,
        choices,
        selected,
        since_ms: 0,
    })
}

/// A line without a box's edges (`│ … │`) and trailing blanks.
fn unboxed(line: &str) -> String {
    let line = line.trim_end();
    let line = line.strip_suffix('│').unwrap_or(line).trim_end();
    let trimmed = line.trim_start();
    match trimmed.strip_prefix('│') {
        Some(inner) => inner.to_owned(),
        None => line.to_owned(),
    }
}

/// Where the input box starts: the last `❯` line under the last choice, or the end.
fn input_box(lines: &[String]) -> usize {
    for (i, line) in lines.iter().enumerate().rev() {
        if option(line).is_some() {
            break;
        }
        let t = line.trim_start();
        if t == "❯" || t.starts_with("❯ ") || t == ">" || t.starts_with("> ") {
            return i;
        }
    }
    lines.len()
}

/// A choice line: highlighted or not, its number, its label (without the wide-gapped
/// description after it; "(esc)" kept, as iter-864 showed it).
fn option(line: &str) -> Option<(bool, u32, String)> {
    let t = line.trim_start();
    let (highlighted, t) = match t.strip_prefix(['❯', '›', '>']) {
        Some(rest) => (true, rest.trim_start()),
        None => (false, t.trim_start_matches(['↑', '↓']).trim_start()),
    };
    let (number, label) = t.split_once(". ")?;
    if number.is_empty() || number.len() > 2 || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let label = label.split("  ").next().unwrap_or("").trim();
    let number = number.parse().ok()?;
    (!label.is_empty()).then(|| (highlighted, number, label.to_owned()))
}

/// The choices numbered 1, 2, 3… in order (description lines between them skipped), and the
/// index of the highlighted one.
fn choices(lines: &[String]) -> (Vec<Choice>, usize) {
    let mut out = Vec::new();
    let mut selected = 0;
    for (highlighted, number, label) in lines.iter().filter_map(|l| option(l)) {
        if number as usize != out.len() + 1 {
            break;
        }
        if highlighted {
            selected = out.len();
        }
        let (checked, label) = boxed(&label);
        out.push(Choice {
            key: number.to_string(),
            typed: label.trim_end_matches('.') == "Type something",
            label: label.to_owned(),
            checked,
        });
    }
    (out, selected)
}

/// A choice's box in a question taking several ("[ ] Apple", "[✔] Pear"), and its words.
fn boxed(label: &str) -> (Option<bool>, &str) {
    for (mark, ticked) in [
        ("[ ] ", false),
        ("[✔] ", true),
        ("[✓] ", true),
        ("[×] ", true),
    ] {
        if let Some(rest) = label.strip_prefix(mark) {
            return (Some(ticked), rest);
        }
    }
    (None, label)
}

/// A question taking several has a Submit row under its boxes: a choice of its own (`SUBMIT`),
/// after the last box, taken by Enter when the cursor is on it.
fn submit(lines: &[String], choices: &mut Vec<Choice>, selected: &mut usize) {
    let Some(last) = choices.iter().rposition(|c| c.checked.is_some()) else {
        return;
    };
    let row = lines
        .iter()
        .map(|l| l.trim())
        .find(|t| t.ends_with("Submit"));
    let Some(row) = row.filter(|t| t.trim_start_matches(['❯', '›', '>', ' ']) == "Submit")
    else {
        return;
    };
    let on = row.starts_with(['❯', '›', '>']);
    let at = last + 1;
    choices.insert(
        at,
        Choice {
            key: SUBMIT.into(),
            label: "Submit".into(),
            ..Choice::default()
        },
    );
    if on {
        *selected = at;
    } else if *selected >= at {
        *selected += 1;
    }
}

/// The question's lines above its first choice, from the box's top, a rule, a tab bar or the
/// conversation above it; trimmed, blank lines and an edit's preview (between `╌` rules)
/// dropped.
fn question(lines: &[String]) -> Vec<String> {
    let mut out = Vec::new();
    let mut preview = false;
    for line in lines.iter().rev() {
        let t = line.trim();
        if t.starts_with('╌') {
            preview = !preview;
            continue;
        }
        let edge = t.starts_with(['╭', '╰', '─', '━', '←', '●', '⎿', '✻', '❯'])
            || t.contains('☐')
            || t.contains('☒')
            || t.contains("✔ Submit");
        if edge || out.len() == ABOVE {
            break;
        }
        if !t.is_empty() && !preview {
            out.push(t.to_owned());
        }
    }
    out.reverse();
    out
}

#[cfg(test)]
#[path = "ask_tests.rs"]
mod tests;
