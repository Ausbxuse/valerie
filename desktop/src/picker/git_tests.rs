//! The git scopes' tests: rows parsed as iter-864 did, diffs cut into files, and a scratch repository listed, previewed and checked out.
use std::path::Path;
use std::process::Command;

use super::*;
use crate::picker::git_diff;

#[test]
fn rows_parse_as_iter864() {
    let top = Path::new("/r");
    let show = |it: Option<Item>| it.map(|i| (i.label, i.detail, i.trail, i.go));
    for (line, want) in [
        (" M a/b.rs", Some(("a/b.rs", "modified", "M", "/r/a/b.rs"))),
        (
            "?? new.md",
            Some(("new.md", "untracked", "??", "/r/new.md")),
        ),
        ("R  old -> \"n f\"", Some(("n f", "renamed", "R", "/r/n f"))),
        ("UU x", Some(("x", "conflict", "UU", "/r/x"))),
        ("A  t.py", Some(("t.py", "added", "A", "/r/t.py"))),
        ("x", None),
    ] {
        let want = want.map(|(l, d, t, p)| (l.into(), d.into(), t.into(), Go::File(p.into())));
        assert_eq!(show(change(top, line)), want, "{line}");
    }
    let c = commit(top, "abc1234\x1f2026-12-01\x1fZ\x1fHEAD -> main\x1fFix it");
    let c = show(c).unwrap();
    assert_eq!(
        (c.0.as_str(), c.1.as_str(), c.2.as_str()),
        ("Fix it", "abc1234 · HEAD -> main", "2026-12-01 Z")
    );
    let b = show(branch(top, "*\x1fmain\x1f2 days ago\x1fFix it")).unwrap();
    assert_eq!((b.0.as_str(), b.3), ("* main", Go::Branch("main".into())));
    assert_eq!(branch(top, " \x1forigin/HEAD\x1fnow\x1fx"), None);
    assert_eq!(checkout_name("origin/dev", "origin\n"), "dev");
    assert_eq!(checkout_name("dev", "origin\n"), "dev");
}

#[test]
fn diff_cut_into_files() {
    let text = "Z · 2026-12-01\n\nFix it\n\ndiff --git a/x.rs b/x.rs\nindex 1..2\n--- a/x.rs\n+++ b/x.rs\n@@ -1,2 +1,2 @@\n a\n-b\n+c\n@@ -9 +9 @@\n+d\ndiff --git a/y b/y\n@@ -0,0 +1 @@\n+y\n";
    let (head, files) = git_diff::files(text);
    assert_eq!(head, ["Z · 2026-12-01", "", "Fix it"]);
    let names: Vec<_> = files
        .iter()
        .map(|(n, d)| (n.as_str(), d.added, d.removed, d.lines.len()))
        .collect();
    assert_eq!(names, [("x.rs", 2, 1, 5), ("y", 1, 0, 1)]);
}

fn git(dir: &Path, args: &[&str]) {
    let ok = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .output()
        .unwrap();
    assert!(
        ok.status.success(),
        "{}",
        String::from_utf8_lossy(&ok.stderr)
    );
}

/// A throwaway repository: two commits on main, a branch, a changed and a new file.
#[test]
fn a_scratch_repo_lists_previews_and_checks_out() {
    let dir = std::env::temp_dir().join(format!("valerie-gitpick-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-qm", "first"]);
    git(&dir, &["branch", "dev"]);
    std::fs::write(dir.join("a.txt"), "two\n").unwrap();
    git(&dir, &["commit", "-qam", "second"]);
    std::fs::write(dir.join("a.txt"), "three\n").unwrap();
    std::fs::write(dir.join("sub/new.md"), "hi\n").unwrap();
    let at = At {
        dir: dir.join("sub"),
        host: None,
    };
    let (top, ch) = rows(&at, Kind::Change);
    let top = top.unwrap();
    let names: Vec<_> = ch
        .iter()
        .map(|i| (i.label.as_str(), i.detail.as_str()))
        .collect();
    assert_eq!(names, [("a.txt", "modified"), ("sub/new.md", "untracked")]);
    let args = preview_args(&ch[0].go, &top).unwrap();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (_, files) = git_diff::files(&at.git(&args).unwrap());
    assert_eq!((files[0].1.added, files[0].1.removed), (1, 1));
    let (_, commits) = rows(&at, Kind::Commit);
    assert_eq!(
        commits.iter().map(|i| i.label.as_str()).collect::<Vec<_>>(),
        ["second", "first"]
    );
    let Go::Commit(h) = &commits[0].go else {
        panic!()
    };
    let patch = std::fs::read_to_string(patch_file(&at, &Go::Commit(h.into())).unwrap()).unwrap();
    assert!(patch.contains("+two"), "{patch}");
    let (_, br) = rows(&at, Kind::Branch);
    assert!(br.iter().any(|i| i.label == "* main") && br.iter().any(|i| i.label == "dev"));
    // a changed file in the way: git refuses, and says why
    assert!(checkout(&at, "dev").unwrap_err().contains("overwritten"));
    git(&dir, &["checkout", "-q", "--", "a.txt"]);
    checkout(&at, "dev").unwrap();
    let (_, br) = rows(&at, Kind::Branch);
    assert!(br.iter().any(|i| i.label == "* dev"));
    std::fs::write(dir.join("a.txt"), "stashed\n").unwrap();
    git(&dir, &["stash", "push", "-q", "-m", "keep this"]);
    let (_, st) = rows(&at, Kind::Stash);
    let st: Vec<_> = st.iter().map(|i| (i.label.as_str(), &i.go)).collect();
    assert_eq!(st, [("On dev: keep this", &Go::Stash("stash@{0}".into()))]);
    let patch = std::fs::read_to_string(patch_file(&at, st[0].1).unwrap()).unwrap();
    assert!(patch.contains("+stashed"), "{patch}");
    let _ = std::fs::remove_dir_all(&dir);
}
