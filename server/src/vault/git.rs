//! The vault's notes under git, kept hidden beside the vault, not in it (a `.git` there would
//! travel with Syncthing): `~/.Valkrie.git` for `~/Valkrie`. Only notes are tracked (EXCLUDE): no
//! hidden folders, pictures, recordings or PDFs, so it stays a few MB.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What's tracked: notes only.
const EXCLUDE: &str = "\
# Written by valerie-server (vault/git.rs): only notes are tracked.
*
!*/
!*.md
!*.times
!*.valkrie
!*.paper.json
.*
";

/// Whether git tracks `rel` (see EXCLUDE).
pub fn tracked(rel: &str) -> bool {
    let kinds = [".md", ".times", ".valkrie", ".paper.json"];
    !rel.split('/').any(|c| c.starts_with('.')) && kinds.iter().any(|e| rel.ends_with(e))
}

pub struct Repo {
    pub git_dir: PathBuf,
    pub work: PathBuf,
    /// This machine's name: the author of changes no device made.
    pub me: String,
}

impl Repo {
    /// Where the repository of the vault at `work` is kept: hidden beside it (`~/.Valkrie.git`).
    pub fn place(work: &Path) -> PathBuf {
        let name = work.file_name().unwrap_or_default().to_string_lossy();
        work.with_file_name(format!(".{name}.git"))
    }

    /// The repository at `git_dir` for `work`, made (everything there now its first commit)
    /// when there is none yet.
    pub fn open(work: &Path, git_dir: &Path, me: &str) -> Result<Repo, String> {
        let r = Repo {
            git_dir: git_dir.into(),
            work: work.into(),
            me: me.into(),
        };
        if !git_dir.join("HEAD").exists() {
            std::fs::create_dir_all(git_dir).map_err(|e| e.to_string())?;
            r.git(&["init", "-q"], None)?;
        }
        let info = git_dir.join("info");
        std::fs::create_dir_all(&info).map_err(|e| e.to_string())?;
        if std::fs::read_to_string(info.join("exclude"))
            .ok()
            .as_deref()
            != Some(EXCLUDE)
        {
            std::fs::write(info.join("exclude"), EXCLUDE).map_err(|e| e.to_string())?;
        }
        if r.git(&["rev-parse", "-q", "--verify", "HEAD"], None)
            .is_err()
        {
            r.commit(me, "The vault as it was")?;
        }
        Ok(r)
    }

    fn git(&self, args: &[&str], author: Option<&str>) -> Result<String, String> {
        let mut c = Command::new("git");
        c.arg("--git-dir")
            .arg(&self.git_dir)
            .arg("--work-tree")
            .arg(&self.work);
        c.args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "commit.gpgsign=false",
        ]);
        c.args(["-c", "core.quotepath=off", "-c", "user.name=valerie-server"]);
        c.arg("-c")
            .arg(format!("user.email=valerie-server@{}", self.me));
        c.current_dir(&self.work);
        if let Some(a) = author {
            let mail = format!("{}@valerie", a.to_lowercase());
            c.env("GIT_AUTHOR_NAME", a).env("GIT_AUTHOR_EMAIL", mail);
        }
        let out = c.args(args).output().map_err(|e| format!("git: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            return Err(format!("git {}: {}", args[0], err.trim()));
        }
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// Every change committed as `author`: the new commit, or `None` when nothing tracked changed.
    pub fn commit(&self, author: &str, message: &str) -> Result<Option<String>, String> {
        self.git(&["add", "-A"], None)?;
        let clean = self.git(&["diff", "--cached", "--quiet"], None).is_ok();
        if clean
            && self
                .git(&["rev-parse", "-q", "--verify", "HEAD"], None)
                .is_ok()
        {
            return Ok(None);
        }
        self.git(
            &["commit", "-q", "--no-verify", "-m", message],
            Some(author),
        )?;
        Ok(Some(
            self.git(&["rev-parse", "HEAD"], None)?.trim().to_string(),
        ))
    }

    /// Which of `paths` have changes not yet committed.
    pub fn uncommitted(&self, paths: &BTreeSet<String>) -> BTreeSet<String> {
        let mut args = vec!["status", "--porcelain", "-z", "--no-renames"];
        args.extend(["--untracked-files=all", "--"]);
        args.extend(paths.iter().map(|p| p.as_str()));
        let out = self.git(&args, None).unwrap_or_default();
        out.split('\0')
            .filter(|e| e.len() > 3)
            .map(|e| e[3..].to_string())
            .filter(|p| paths.contains(p))
            .collect()
    }

    /// `rel` as the last commit has it (empty when it had none).
    pub fn at_head(&self, rel: &str) -> String {
        self.git(&["show", &format!("HEAD:{rel}")], None)
            .unwrap_or_default()
    }

    /// The last `n` commits: author and subject, newest first.
    pub fn log(&self, n: usize) -> Vec<(String, String)> {
        let n = format!("-n{n}");
        let out = self.git(&["log", &n, "--format=%an%x1f%s"], None);
        let out = out.unwrap_or_default();
        out.lines()
            .filter_map(|l| l.split_once('\u{1f}'))
            .map(|(a, s)| (a.to_string(), s.to_string()))
            .collect()
    }
}
