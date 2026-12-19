//! Tests of `shell_output`: which files may be read, and their end as a terminal left it.

use super::*;

#[test]
fn only_claude_codes_output_files_are_read() {
    let ok = Path::new("/tmp/claude-1000/-home-x/s1/tasks/b1.output");
    assert!(allowed(ok, 1000));
    assert!(!allowed(ok, 1001));
    assert!(!allowed(
        Path::new("/tmp/claude-1000/../etc/b.output"),
        1000
    ));
    assert!(!allowed(
        Path::new("/tmp/claude-1000/s1/tasks/b1.txt"),
        1000
    ));
    assert!(!allowed(Path::new("/home/x/b1.output"), 1000));
    assert!(!allowed(Path::new("tmp/claude-1000/b1.output"), 1000));
}

#[test]
fn escapes_go_and_a_carriage_return_leaves_its_last_part() {
    let text = "\x1b[1;32mok\x1b[0m line\n\x1b]0;title\x07 10%\r 50%\r100%\r\nend\n";
    assert_eq!(shown(text, false), "ok line\n100%\nend");
    assert_eq!(strip("a\x1b]8;;http://x\x1b\\b\x1b=c"), "abc");
}

#[test]
fn a_cut_first_line_goes_and_the_last_lines_stay() {
    assert_eq!(shown("tail of a line\nwhole\n", true), "whole");
    assert_eq!(shown("only part", true), "only part");
    let many: String = (1..=50).map(|i| format!("{i}\n")).collect();
    let kept = shown(&many, false);
    assert_eq!(kept.lines().count(), TAIL_LINES);
    assert!(kept.starts_with("11\n") && kept.ends_with("\n50"));
}

#[test]
fn the_tail_reads_the_end_of_a_long_file() {
    let dir = std::env::temp_dir().join(format!("valerie-shell-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("b1.output");
    let long: String = (0..2000).map(|i| format!("line {i}\n")).collect();
    std::fs::write(&file, long).unwrap();
    let end = tail(&file).unwrap();
    assert!(end.ends_with("line 1999") && end.lines().count() == TAIL_LINES);
    assert_eq!(tail(&dir.join("gone.output")), None);
    std::fs::remove_dir_all(&dir).unwrap();
}
