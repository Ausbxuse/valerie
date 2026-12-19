//! A repository's branch and change counts from `git status --porcelain=v2 --branch` (iter-864 chrome/gitinfo.rs), and its capsules (`+a ~m −d ↑n`).

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GitStatus {
    /// Branch name, or the short commit when detached.
    pub branch: String,
    /// New files: staged additions and untracked files.
    pub added: u32,
    /// Modified, renamed, copied, type-changed or unmerged.
    pub modified: u32,
    pub deleted: u32,
    pub ahead: u32,
}

/// What a header capsule says and how it is tinted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    Add,
    Change,
    Delete,
    /// Commits ahead: faint text, no capsule.
    Ahead,
}

impl GitStatus {
    /// The counts as capsules, a zero left out.
    pub fn counts(&self) -> Vec<(String, Count)> {
        [
            (self.added, "+", Count::Add),
            (self.modified, "~", Count::Change),
            (self.deleted, "\u{2212}", Count::Delete),
            (self.ahead, "↑", Count::Ahead),
        ]
        .into_iter()
        .filter(|(n, ..)| *n > 0)
        .map(|(n, sign, c)| (format!("{sign}{n}"), c))
        .collect()
    }
}

/// Parses `git status --porcelain=v2 --branch` output.
pub fn parse(out: &str) -> GitStatus {
    let mut g = GitStatus::default();
    let mut oid = "";
    for line in out.lines() {
        if let Some(h) = line.strip_prefix("# branch.head ") {
            g.branch = h.trim().to_owned();
        } else if let Some(o) = line.strip_prefix("# branch.oid ") {
            oid = o.trim();
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let ahead = ab.split_whitespace().find_map(|p| p.strip_prefix('+'));
            g.ahead = ahead.and_then(|n| n.parse().ok()).unwrap_or(0);
        } else if line.starts_with("? ") {
            g.added += 1;
        } else if line.starts_with("u ") {
            g.modified += 1;
        } else if let Some(rest) = line.strip_prefix("1 ").or_else(|| line.strip_prefix("2 ")) {
            match rest.as_bytes() {
                [b'D', ..] | [_, b'D', ..] => g.deleted += 1,
                [b'A', ..] => g.added += 1,
                _ => g.modified += 1,
            }
        }
    }
    if g.branch == "(detached)" || g.branch.is_empty() {
        g.branch = match oid {
            "" | "(initial)" => "(initial)".into(),
            _ => oid.chars().take(7).collect(),
        };
    }
    g
}

/// The git folder of the repository holding `dir` (following a worktree's `.git` file).
pub fn git_dir(dir: &Path) -> Option<PathBuf> {
    dir.ancestors().find_map(|d| {
        let dot = d.join(".git");
        if dot.is_dir() {
            return Some(dot);
        }
        let text = std::fs::read_to_string(&dot).ok()?;
        let p = PathBuf::from(text.trim().strip_prefix("gitdir: ")?);
        Some(if p.is_absolute() { p } else { d.join(p) })
    })
}

/// `git status` for the repository holding `dir`; None outside one (or without git). Never
/// takes the index lock, so the user's own git is never blocked.
pub fn read(dir: &Path) -> Option<GitStatus> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "--no-optional-locks",
            "status",
            "--porcelain=v2",
            "--branch",
        ])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse(&String::from_utf8_lossy(&out.stdout)))
}

#[cfg(test)]
#[path = "status_tests.rs"]
mod tests;
