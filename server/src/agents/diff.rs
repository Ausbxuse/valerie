//! An Edit, MultiEdit or Write call's change as diff lines: a line diff of `old_string` against
//! `new_string` (longest common subsequence), each edit of a MultiEdit after a gap, capped.

use serde_json::Value;
use valerie_proto::agents::DIFF_LINES;
use valerie_proto::{Change, Diff, DiffLine};

/// Past this many lines a side, the middle of an edit shows as all removed, then all added.
const LCS_LINES: usize = 1000;

/// The change a call with this tool name and input makes; `None` for other tools.
pub fn of(name: &str, input: &Value) -> Option<Diff> {
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_owned();
    let edits: Vec<(String, String)> = match name {
        "Edit" => vec![(text(input, "old_string"), text(input, "new_string"))],
        "MultiEdit" => input["edits"]
            .as_array()?
            .iter()
            .map(|e| (text(e, "old_string"), text(e, "new_string")))
            .collect(),
        "Write" => vec![(String::new(), text(input, "content"))],
        _ => return None,
    };
    let mut all = Vec::new();
    for (i, (old, new)) in edits.iter().enumerate() {
        if i > 0 {
            all.push(line(Change::Gap, ""));
        }
        all.extend(lines(old, new));
    }
    Some(capped(all))
}

/// These lines as a change: counted whole, cut at `DIFF_LINES` with a closing `Gap`.
pub fn capped(mut lines: Vec<DiffLine>) -> Diff {
    let added = count(&lines, Change::Added);
    let removed = count(&lines, Change::Removed);
    if lines.len() > DIFF_LINES {
        lines.truncate(DIFF_LINES);
        lines.push(line(Change::Gap, ""));
    }
    Diff {
        added,
        removed,
        lines,
    }
}

/// `old` turned into `new`, line by line.
pub fn lines(old: &str, new: &str) -> Vec<DiffLine> {
    let old: Vec<&str> = old.lines().collect();
    let new: Vec<&str> = new.lines().collect();
    let same_start = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let rest = (old.len() - same_start).min(new.len() - same_start);
    let same_end = (0..rest)
        .take_while(|&i| old[old.len() - 1 - i] == new[new.len() - 1 - i])
        .count();
    let (a, b) = (
        &old[same_start..old.len() - same_end],
        &new[same_start..new.len() - same_end],
    );
    let mut out: Vec<DiffLine> = old[..same_start]
        .iter()
        .map(|t| line(Change::Same, t))
        .collect();
    if a.len() > LCS_LINES || b.len() > LCS_LINES {
        out.extend(a.iter().map(|t| line(Change::Removed, t)));
        out.extend(b.iter().map(|t| line(Change::Added, t)));
    } else {
        out.extend(middle(a, b));
    }
    out.extend(
        old[old.len() - same_end..]
            .iter()
            .map(|t| line(Change::Same, t)),
    );
    out
}

/// The longest common subsequence's walk: removals before additions where they meet.
fn middle(a: &[&str], b: &[&str]) -> Vec<DiffLine> {
    let width = b.len() + 1;
    // longest[i * width + j]: the LCS length of a[i..] and b[j..].
    let mut longest = vec![0u32; (a.len() + 1) * width];
    for i in (0..a.len()).rev() {
        for j in (0..b.len()).rev() {
            longest[i * width + j] = if a[i] == b[j] {
                longest[(i + 1) * width + j + 1] + 1
            } else {
                longest[(i + 1) * width + j].max(longest[i * width + j + 1])
            };
        }
    }
    let (mut i, mut j, mut out) = (0, 0, Vec::new());
    while i < a.len() || j < b.len() {
        if i < a.len() && j < b.len() && a[i] == b[j] {
            out.push(line(Change::Same, a[i]));
            (i, j) = (i + 1, j + 1);
        } else if j == b.len()
            || (i < a.len() && longest[(i + 1) * width + j] >= longest[i * width + j + 1])
        {
            out.push(line(Change::Removed, a[i]));
            i += 1;
        } else {
            out.push(line(Change::Added, b[j]));
            j += 1;
        }
    }
    out
}

pub fn line(change: Change, text: &str) -> DiffLine {
    DiffLine {
        change,
        text: text.to_owned(),
    }
}

fn count(lines: &[DiffLine], change: Change) -> u32 {
    lines.iter().filter(|l| l.change == change).count() as u32
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// The diff as text: ' ' same, '+' added, '-' removed, '~' gap.
    fn shown(lines: &[DiffLine]) -> Vec<String> {
        let sign = |c| match c {
            Change::Same => ' ',
            Change::Added => '+',
            Change::Removed => '-',
            Change::Gap => '~',
        };
        lines
            .iter()
            .map(|l| format!("{}{}", sign(l.change), l.text))
            .collect()
    }

    #[test]
    fn lines_diff() {
        let check: [(&str, &str, &[&str]); 5] = [
            ("a\nb\nc", "a\nB\nc", &[" a", "-b", "+B", " c"]),
            ("", "x\ny", &["+x", "+y"]),
            ("x\ny", "", &["-x", "-y"]),
            ("a\nc", "a\nb\nc", &[" a", "+b", " c"]),
            ("p\nq\nr\ns", "q\ns\nt", &["-p", " q", "-r", " s", "+t"]),
        ];
        for (old, new, want) in check {
            assert_eq!(shown(&lines(old, new)), want, "{old:?} -> {new:?}");
        }
    }

    #[test]
    fn calls_carry_their_change() {
        let multi = json!({"edits":[
            {"old_string":"a","new_string":"b"},
            {"old_string":"c\nd","new_string":"c"}
        ]});
        let diff = of("MultiEdit", &multi).unwrap();
        assert_eq!(shown(&diff.lines), ["-a", "+b", "~", " c", "-d"]);
        assert_eq!((diff.added, diff.removed), (1, 2));
        let write = of("Write", &json!({"content":"x\ny\n"})).unwrap();
        assert_eq!((write.added, write.removed, write.lines.len()), (2, 0, 2));
        assert_eq!(of("Read", &json!({})), None);
    }

    #[test]
    fn a_long_change_is_cut_but_counted() {
        let content: String = (0..500).map(|i| format!("{i}\n")).collect();
        let diff = of("Write", &json!({ "content": content })).unwrap();
        assert_eq!(diff.added, 500);
        assert_eq!(diff.lines.len(), DIFF_LINES + 1);
        assert_eq!(diff.lines.last().unwrap().change, Change::Gap);
    }
}
