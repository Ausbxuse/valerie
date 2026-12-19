//! Tests of the git status reader: porcelain lines, capsules, a real repository.

use super::*;

const SAMPLE: &str = "\
# branch.oid 4f2c9a1d0e5b6c7a8f9e0d1c2b3a4f5e6d7c8b9a
# branch.head main
# branch.upstream origin/main
# branch.ab +2 -1
1 .M N... 100644 100644 100644 aaaa bbbb src/main.rs
1 M. N... 100644 100644 100644 aaaa bbbb src/pane.rs
1 MM N... 100644 100644 100644 aaaa bbbb DESIGN.md
1 A. N... 000000 100644 100644 0000 bbbb src/git.rs
1 .D N... 100644 100644 000000 aaaa 0000 old.rs
1 D. N... 100644 000000 000000 aaaa 0000 older.rs
2 R. N... 100644 100644 100644 aaaa bbbb R100 new name.rs\told name.rs
u UU N... 100644 100644 100644 100644 aaaa bbbb cccc conflict.rs
? notes.txt
? more.txt
";

#[test]
fn counts_and_branch() {
    let g = parse(SAMPLE);
    let want = GitStatus {
        branch: "main".into(),
        added: 3,
        modified: 5,
        deleted: 2,
        ahead: 2,
    };
    assert_eq!(g, want);
    let caps: Vec<String> = g.counts().into_iter().map(|c| c.0).collect();
    assert_eq!(caps, ["+3", "~5", "\u{2212}2", "↑2"]);
}

#[test]
fn detached_initial_and_clean() {
    let g = parse("# branch.oid 4f2c9a1d0e5b\n# branch.head (detached)\n");
    assert_eq!(g.branch, "4f2c9a1");
    let g = parse("# branch.oid (initial)\n# branch.head master\n? a\n");
    assert_eq!((g.branch.as_str(), g.added), ("master", 1));
    assert_eq!(parse("").branch, "(initial)");
    assert!(
        parse("# branch.head x\n").counts().is_empty(),
        "clean: no capsules"
    );
}

#[test]
fn a_real_repository_and_a_worktree_file() {
    let dir = std::env::temp_dir().join(format!("valerie-git-status-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let git = |args: &[&str]| {
        let ok = Command::new("git")
            .arg("-C")
            .arg(&dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args([
                "-c",
                "init.defaultBranch=trunk",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .output()
            .is_ok_and(|o| o.status.success());
        assert!(ok, "git {args:?}");
    };
    git(&["init", "-q"]);
    std::fs::write(dir.join("a"), "1").unwrap();
    std::fs::write(dir.join("b"), "1").unwrap();
    git(&["add", "a", "b"]);
    git(&["commit", "-q", "-m", "x"]);
    std::fs::write(dir.join("a"), "2").unwrap();
    std::fs::remove_file(dir.join("b")).unwrap();
    std::fs::write(dir.join("c"), "new").unwrap();
    let g = read(&dir.join("sub")).expect("status");
    assert_eq!(
        (g.branch.as_str(), g.added, g.modified, g.deleted),
        ("trunk", 1, 1, 1)
    );
    assert_eq!(git_dir(&dir.join("sub")), Some(dir.join(".git")));
    std::fs::write(dir.join("sub/.git"), "gitdir: ../.git\n").unwrap();
    assert_eq!(git_dir(&dir.join("sub")), Some(dir.join("sub/../.git")));
    let _ = std::fs::remove_dir_all(&dir);
}
