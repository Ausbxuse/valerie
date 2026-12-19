//! git's unified diff text cut into its files, each as the `Diff` the thread's edit cards draw
//! (`agents::diff::card`): context, added and removed lines, a gap between hunks and after the cut.

use valerie_proto::agents::DIFF_LINES;
use valerie_proto::{Change, Diff, DiffLine};

/// The text before the first file (a commit's author line and message), then each file's name
/// and its diff.
pub fn files(text: &str) -> (Vec<String>, Vec<(String, Diff)>) {
    let mut head = Vec::new();
    let mut files: Vec<(String, Diff)> = Vec::new();
    let mut in_hunk = false;
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("diff --git ") {
            let name = rest.rsplit_once(" b/").map_or(rest, |(_, b)| b);
            files.push((name.to_string(), Diff::default()));
            in_hunk = false;
            continue;
        }
        let Some((_, d)) = files.last_mut() else {
            head.push(l.to_string());
            continue;
        };
        if l.starts_with("@@") {
            if in_hunk {
                push(d, Change::Gap, "");
            }
            in_hunk = true;
            continue;
        }
        if !in_hunk {
            continue;
        }
        let (change, body) = match l.split_at(l.len().min(1)) {
            ("+", b) => (Change::Added, b),
            ("-", b) => (Change::Removed, b),
            (" ", b) | ("", b) => (Change::Same, b),
            _ => continue,
        };
        match change {
            Change::Added => d.added += 1,
            Change::Removed => d.removed += 1,
            _ => {}
        }
        push(d, change, body);
    }
    while head.last().is_some_and(|l: &String| l.trim().is_empty()) {
        head.pop();
    }
    (head, files)
}

/// Every line of a new file as added (an untracked file has no diff).
pub fn added(text: &str) -> Diff {
    let mut d = Diff::default();
    for l in text.lines() {
        d.added += 1;
        push(&mut d, Change::Added, l);
    }
    d
}

fn push(d: &mut Diff, change: Change, text: &str) {
    match d.lines.len() {
        n if n < DIFF_LINES => d.lines.push(DiffLine {
            change,
            text: text.to_string(),
        }),
        DIFF_LINES => d.lines.push(DiffLine {
            change: Change::Gap,
            text: String::new(),
        }),
        _ => {}
    }
}
