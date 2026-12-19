//! The git scopes (iter-864's git_status, git_commits, git_branches): git run in the window's
//! folder, here or over the window host's ssh, its output parsed into rows; a row's patch or log;
//! a commit's patch kept as a file to open; a branch checked out.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::grep::home_dir;
use super::item::{Go, Item, Kind};
use crate::term::control::quote;
use crate::term::remote::line_over_ssh;

/// `git` as every git scope runs it: no pager, no colour, paths as they are, no index lock.
const GIT: &str = "git --no-pager -c core.quotepath=off -c color.ui=never --no-optional-locks";

/// A git output line's row (the repository's top level given).
type Parse = fn(&Path, &str) -> Option<Item>;

/// Where git runs: the window's folder and host (`None`: here).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct At {
    pub dir: PathBuf,
    pub host: Option<String>,
}

impl At {
    /// `line` run in the folder (`~` the host's home), through ssh on another machine.
    pub(super) fn command(&self, line: &str) -> Command {
        let at = home_dir(&self.dir, self.host.as_deref());
        let Some(host) = &self.host else {
            let mut cmd = Command::new("sh");
            cmd.args(["-c", &format!("cd {} && {line}", quote(&at))]);
            return cmd;
        };
        line_over_ssh(host, &format!("cd {at} && {line}"))
    }

    /// What `git <args>` prints (stderr when stdout is empty); Err when it failed.
    pub fn git(&self, args: &[&str]) -> Result<String, String> {
        let words: Vec<String> = args.iter().map(|a| quote(a)).collect();
        let out = self
            .command(&format!("{GIT} {}", words.join(" ")))
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        match out.status.success() {
            true => Ok(text),
            false => Err(String::from_utf8_lossy(&out.stderr).into_owned()),
        }
    }
}

/// The rows of a git scope: the repository's top level, then its rows (empty outside a repo).
pub fn rows(at: &At, kind: Kind) -> (Option<PathBuf>, Vec<Item>) {
    let Some(top) = at.git(&["rev-parse", "--show-toplevel"]).ok() else {
        return (None, Vec::new());
    };
    let top = PathBuf::from(top.trim());
    let (args, parse): (&[&str], Parse) = match kind {
        Kind::Change => (
            &["status", "--porcelain=v1", "--untracked-files=all"],
            change,
        ),
        Kind::Commit => (
            &[
                "log",
                "--date=short",
                "--format=%h%x1f%ad%x1f%an%x1f%D%x1f%s",
                "-n",
                "5000",
            ],
            commit,
        ),
        Kind::Stash => (&["stash", "list", "--format=%gd%x1f%cr%x1f%gs"], stash),
        _ => (
            &[
                "branch",
                "--all",
                "--sort=-committerdate",
                "--format=%(HEAD)%1f%(refname:short)%1f%(committerdate:relative)%1f%(subject)",
            ],
            branch,
        ),
    };
    let out = at.git(args).unwrap_or_default();
    let items = out.lines().filter_map(|l| parse(&top, l)).collect();
    (Some(top), items)
}

/// A `git status --porcelain=v1` line: the path (a rename's new one) bright, what happened dim,
/// the two status letters at the end; Enter opens the file.
pub fn change(top: &Path, line: &str) -> Option<Item> {
    let (xy, rest) = (line.get(..2)?, line.get(3..)?);
    let path = rest.rsplit_once(" -> ").map_or(rest, |(_, new)| new);
    let path = path.trim_matches('"');
    let word = match xy.as_bytes() {
        [b'?', _] => "untracked",
        [b'U', _] | [_, b'U'] | [b'A', b'A'] | [b'D', b'D'] => "conflict",
        [b'D', _] | [_, b'D'] => "deleted",
        [b'R', _] => "renamed",
        [b'A', _] => "added",
        [_, b' '] => "staged",
        _ => "modified",
    };
    let go = Go::File(top.join(path));
    let mut it = Item::new(Kind::Change, path.into(), word.into(), go);
    it.trail = xy.trim().into();
    Some(it)
}

/// A `git log` line: the subject bright, the short hash and refs dim, date and author at the end;
/// Enter opens the commit's patch.
pub fn commit(_: &Path, line: &str) -> Option<Item> {
    let mut f = line.splitn(5, '\x1f');
    let (hash, date, author, refs, subject) =
        (f.next()?, f.next()?, f.next()?, f.next()?, f.next()?);
    if hash.is_empty() {
        return None;
    }
    let detail = match refs.trim() {
        "" => hash.to_string(),
        r => format!("{hash} · {r}"),
    };
    let mut it = Item::new(
        Kind::Commit,
        subject.into(),
        detail,
        Go::Commit(hash.into()),
    );
    it.trail = format!("{date} {author}");
    Some(it)
}

/// A `git branch --all` line: the name (`* ` before the current one), its last subject dim, its
/// age at the end; remote `HEAD`s and detached heads left out. Enter checks it out once confirmed.
pub fn branch(_: &Path, line: &str) -> Option<Item> {
    let mut f = line.splitn(4, '\x1f');
    let (head, name, age, subject) = (f.next()?, f.next()?, f.next()?, f.next().unwrap_or(""));
    if name.trim().is_empty() || name.ends_with("/HEAD") || name.starts_with('(') || name == "HEAD"
    {
        return None;
    }
    let label = match head {
        "*" => format!("* {name}"),
        _ => name.to_string(),
    };
    let mut it = Item::new(Kind::Branch, label, subject.into(), Go::Branch(name.into()));
    it.trail = age.into();
    Some(it)
}

/// A `git stash list` line: its message bright, `stash@{n}` dim, its age at the end; Enter opens
/// its patch.
pub fn stash(_: &Path, line: &str) -> Option<Item> {
    let mut f = line.splitn(3, '\x1f');
    let (name, age, msg) = (f.next()?, f.next()?, f.next().unwrap_or(""));
    if name.is_empty() {
        return None;
    }
    let mut it = Item::new(Kind::Stash, msg.into(), name.into(), Go::Stash(name.into()));
    it.trail = age.into();
    Some(it)
}

/// What the preview of a row shows: `git diff HEAD` of a changed file, a commit's or a stash's
/// patch, a branch's log.
pub fn preview_args(go: &Go, top: &Path) -> Option<Vec<String>> {
    let v = |a: &[&str]| a.iter().map(|s| s.to_string()).collect();
    Some(match go {
        Go::File(p) => {
            let rel = p
                .strip_prefix(top)
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned();
            v(&["diff", "HEAD", "--", &format!(":(top,literal){rel}")])
        }
        Go::Commit(h) => v(&["show", "--format=%an · %ad%n%n%B", "--date=short", h]),
        Go::Stash(s) => v(&["stash", "show", "--patch", "--include-untracked", s]),
        Go::Branch(b) => v(&[
            "log",
            "--date=short",
            "--format=%h %ad %an  %s",
            "-n",
            "300",
            b,
        ]),
        _ => return None,
    })
}

/// An untracked file's text (it has no diff against HEAD), at most `cap` lines.
pub fn untracked(at: &At, path: &Path, cap: usize) -> String {
    let p = quote(&path.to_string_lossy());
    let out = at
        .command(&format!("head -n {cap} {p}"))
        .stdin(Stdio::null())
        .output();
    out.map(|o| String::from_utf8_lossy(&o.stdout).into_owned())
        .unwrap_or_default()
}

/// A commit's or a stash's patch written to a scratch file on the window's machine (iter-864
/// opened it as a scratch buffer); its path, to open.
pub fn patch_file(at: &At, go: &Go) -> Result<PathBuf, String> {
    let (show, name) = match go {
        Go::Stash(s) => ("stash show --stat --patch --include-untracked", s),
        Go::Commit(h) => ("show --stat --patch --format=fuller", h),
        _ => return Err("no patch".into()),
    };
    let file = name.replace(['@', '{', '}'], "");
    let file = PathBuf::from(format!("/tmp/valerie-git/{file}.diff"));
    let line = format!(
        "mkdir -p /tmp/valerie-git && {GIT} {show} {} > {}",
        quote(name),
        quote(&file.to_string_lossy())
    );
    let out = at.command(&line).stdin(Stdio::null()).output();
    match out {
        Ok(o) if o.status.success() => Ok(file),
        Ok(o) => Err(String::from_utf8_lossy(&o.stderr).into_owned()),
        Err(e) => Err(e.to_string()),
    }
}

/// The name `git checkout` takes for a branch row: a remote one (`origin/x`) by its local name,
/// which git then sets up to track.
pub fn checkout_name(branch: &str, remotes: &str) -> String {
    let local = remotes
        .lines()
        .find_map(|r| branch.strip_prefix(r)?.strip_prefix('/'));
    local.unwrap_or(branch).to_string()
}

/// `git checkout` of the branch; Err holds what git said (its `error:` line).
pub fn checkout(at: &At, branch: &str) -> Result<(), String> {
    let remotes = at.git(&["remote"]).unwrap_or_default();
    let name = checkout_name(branch, &remotes);
    at.git(&["checkout", &name]).map(drop).map_err(|err| {
        let line = err.lines().find(|l| l.starts_with("error:"));
        let line = line.or_else(|| err.lines().next()).unwrap_or("failed");
        line.trim_start_matches("error:").trim().to_string()
    })
}

#[cfg(test)]
#[path = "git_tests.rs"]
mod tests;
