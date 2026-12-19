//! The last turn with edits by file, an edit's hunks, their headers and their rows.

use super::*;
use valerie_proto::agents::Tool;

/// Lines as a diff: ' ' same, '+' added, '-' removed, '~' gap.
fn diff(lines: &[&str]) -> Diff {
    let line = |l: &&str| DiffLine {
        change: match &l[..1] {
            "+" => Change::Added,
            "-" => Change::Removed,
            "~" => Change::Gap,
            _ => Change::Same,
        },
        text: l[1..].into(),
    };
    let n = |s: &str| lines.iter().filter(|l| l.starts_with(s)).count() as u32;
    Diff {
        added: n("+"),
        removed: n("-"),
        lines: lines.iter().map(line).collect(),
    }
}

fn edit(path: &str, lines: &[&str]) -> Message {
    let tool = Tool {
        diff: Some(diff(lines)),
        ..Tool::default()
    };
    Message {
        role: Role::Tool,
        text: path.into(),
        tool: Some(tool),
        ..Message::default()
    }
}

#[test]
fn last_turn_with_edits_by_file() {
    let said = |r| Message::said(r, "hi");
    let msgs = vec![
        said(Role::User),
        edit("/old.rs", &["+x"]),
        said(Role::User),
        edit("/a.rs", &["+x"]),
        edit("/b.rs", &["+x", "+y"]),
        edit("/a.rs", &["-x", "~", "+y"]),
        edit("/same.rs", &[" x"]),
        said(Role::User),
        said(Role::Assistant),
    ];
    let files = last_turn(&msgs);
    let names: Vec<&str> = files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(names, ["/a.rs", "/b.rs"]);
    assert_eq!((files[0].hunks.len(), files[0].counts()), (3, (2, 1)));
    let r = rows(&files);
    let first = [Row::File(0), Row::Hunk(0, 0), Row::Line(0, 0, 0)];
    assert_eq!(r[..3], first);
    let second = [Row::Gap, Row::File(1), Row::Hunk(1, 0), Row::Line(1, 0, 0)];
    assert_eq!(r[7..11], second);
    assert!(last_turn(&[said(Role::User)]).is_empty());
}

#[test]
fn a_cut_diff_keeps_its_counts() {
    let mut d = diff(&["+a", "~", "-b", "~"]);
    d.added = 500;
    let cut = hunks(&d);
    let counts: Vec<_> = cut.iter().map(|h| (h.added, h.removed)).collect();
    assert_eq!(counts, [(1, 0), (499, 1)]);
}

#[test]
fn headers_and_lines_as_git_writes_them() {
    let h = diff(&[" a", "-b", "+B", "+C", " d"]);
    assert_eq!(header(&h, 6), "@@ -6,3 +6,4 @@");
    assert_eq!((first_change(&h), new_before(&h, 3)), (1, 2));
    assert_eq!(text(&h, 6), "@@ -6,3 +6,4 @@\n a\n-b\n+B\n+C\n d");
    assert_eq!(header(&diff(&["+x"]), 1), "@@ -0,0 +1,1 @@");
}
