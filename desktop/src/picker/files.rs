//! The files go to anything offers: every file under the window's project (else the agents'
//! folders here), walked on a thread as iter-864's `fd` (.gitignore kept, hidden files shown,
//! `.git` left out) and streamed in batches, or listed by `rg` on the window's host (the files
//! picked lately are `recent_files`).

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};

use futures::channel::mpsc::UnboundedSender;

use super::git::At;
use super::grep::{Complete, Job, home_dir, stream};
use super::item::{Go, Item};
use crate::term::remote::line_over_ssh;

/// Files walked at most, over every project (iter-864's `FILES_CAP`).
pub const CAP: usize = 1_000_000;
const BATCH: usize = 1024;

/// The projects here a window's files come from: none for a window on another host ([`there`]
/// lists those); a window here with a folder (`~` the home folder), that folder's project
/// (iter-864's `fd` in `project_root`); else the agents' projects on this machine ([`roots`]).
pub fn window_roots(
    dir: Option<&str>,
    host: Option<&str>,
    cwds: impl IntoIterator<Item = String>,
) -> Vec<PathBuf> {
    let dir = dir.map(|d| PathBuf::from(home_dir(Path::new(d), None)));
    match (host, dir.filter(|d| d.is_dir())) {
        (Some(_), _) => Vec::new(),
        (None, Some(dir)) => vec![project_root(&dir)],
        (None, None) => roots(cwds),
    }
}

/// The project a folder belongs to: the nearest folder up with `.git`, else the folder itself.
fn project_root(dir: &Path) -> PathBuf {
    let found = dir.ancestors().find(|p| p.join(".git").exists());
    found.unwrap_or(dir).to_path_buf()
}

/// The projects to walk: the folders that exist on this machine, each once; a folder inside
/// another is walked with it. The home folder itself is never a project.
pub fn roots(cwds: impl IntoIterator<Item = String>) -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let found = cwds
        .into_iter()
        .map(PathBuf::from)
        .filter(|p| Some(p) != home.as_ref() && p.is_dir());
    outermost(found.collect())
}

/// The paths not inside another of them, in their first order, without repeats.
fn outermost(paths: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    for p in &paths {
        let inside = paths.iter().any(|q| q != p && p.starts_with(q));
        if !inside && !out.contains(p) {
            out.push(p.clone());
        }
    }
    out
}

/// A walked file as a row that embeds it, when a note can (iter-864's `fd_media_args`).
pub fn media(mut it: Item) -> Option<Item> {
    const EXT: &str =
        " png jpg jpeg webp gif svg bmp mp4 m4v webm mkv mov mp3 m4a flac wav ogg opus pdf ";
    let Go::File(path) = it.go else {
        return None;
    };
    let ext = path.extension()?.to_string_lossy().to_lowercase();
    it.go = Go::Media(path);
    EXT.contains(&format!(" {ext} ")).then_some(it)
}

/// Walks `roots` on a thread, sending their files (but those in `skip`) in batches; stops at
/// [`CAP`] files or when the receiver is gone.
pub fn walk(roots: Vec<PathBuf>, skip: HashSet<PathBuf>, tx: UnboundedSender<Vec<Item>>) {
    std::thread::spawn(move || {
        let mut sent = 0;
        for root in &roots {
            let mut batch = Vec::with_capacity(BATCH);
            for entry in walker(root).flatten() {
                let file = entry
                    .file_type()
                    .is_some_and(|t| t.is_file() || t.is_symlink());
                if !file || skip.contains(entry.path()) {
                    continue;
                }
                batch.push(Item::file(root, entry.into_path()));
                sent += 1;
                if (batch.len() == BATCH || sent == CAP)
                    && tx.unbounded_send(batch.split_off(0)).is_err()
                {
                    return;
                }
                if sent == CAP {
                    return;
                }
            }
            if !batch.is_empty() && tx.unbounded_send(batch).is_err() {
                return;
            }
        }
    });
}

/// The files of `dir`'s project on `host`, as [`walk`] lists them here: one `rg --files` over the
/// shared ssh connection, its first line the project's folder. Dropping the job ends it.
pub(super) fn there(dir: &Path, host: &str, tx: UnboundedSender<Vec<Item>>) -> (Job, Complete) {
    let mut root: Option<PathBuf> = None;
    stream(&mut listing(dir, host), CAP + 1, tx, move |line| {
        let Some(root) = &root else {
            root = Some(line.into());
            return None;
        };
        Some(Item::file(root, root.join(line)))
    })
}

/// Keep the walk's full million-file limit for active searches. Bound speculative work
/// and the combined warm cache independently, even with many large remote projects.
pub(super) const CACHE_ROWS: usize = 100_000;
static LISTS: LazyLock<Mutex<Listings>> = LazyLock::new(Mutex::default);

#[derive(Default)]
struct Listings {
    kept: Vec<(At, Arc<Vec<Item>>)>,
    pending: Vec<At>,
}

impl Listings {
    fn start(&mut self, at: &At) -> bool {
        if self.pending.contains(at) || self.kept.iter().any(|(k, _)| k == at) {
            return false;
        }
        self.pending.push(at.clone());
        true
    }

    fn store(&mut self, at: At, files: Vec<Item>, budget: usize) {
        self.kept.retain(|(k, _)| *k != at);
        if files.len() > budget || files.is_empty() {
            return;
        }
        let mut rows = files.len()
            + self
                .kept
                .iter()
                .map(|(_, files)| files.len())
                .sum::<usize>();
        while rows > budget || self.kept.len() >= 8 {
            rows -= self.kept.remove(0).1.len();
        }
        self.kept.push((at, Arc::new(files)));
    }
}

pub(super) fn kept(at: &At) -> Option<Arc<Vec<Item>>> {
    let lists = LISTS.lock().expect("kept listings");
    lists
        .kept
        .iter()
        .find(|(k, _)| k == at)
        .map(|(_, files)| files.clone())
}

pub(super) fn keep(at: At, files: Vec<Item>) {
    LISTS
        .lock()
        .expect("kept listings")
        .store(at, files, CACHE_ROWS);
}

/// On a window switch, check membership without copying the entire project. An earlier
/// prefetch finishing late cannot replace a newer listing from the open picker.
pub fn ahead(at: At) {
    let Some(host) = at.host.clone() else { return };
    if !LISTS.lock().expect("kept listings").start(&at) {
        return;
    }
    std::thread::spawn(move || {
        let (tx, rx) = futures::channel::mpsc::unbounded();
        let (_job, complete) = there(&at.dir, &host, tx);
        let files = futures::executor::block_on_stream(rx)
            .flatten()
            .take(CACHE_ROWS + 1)
            .collect();
        let ok = futures::executor::block_on(complete).is_ok();
        let mut lists = LISTS.lock().expect("kept listings");
        lists.pending.retain(|k| *k != at);
        if ok && !lists.kept.iter().any(|(k, _)| *k == at) {
            lists.store(at, files, CACHE_ROWS);
        }
    });
}

fn listing(dir: &Path, host: &str) -> std::process::Command {
    let at = home_dir(dir, Some(host));
    let line = format!(
        "cd {at} && cd \"$(git rev-parse --show-toplevel 2>/dev/null || pwd)\" && pwd && \
         {{ rg --files --hidden --glob '!.git' || [ $? -eq 1 ]; }}"
    );
    line_over_ssh(host, &line)
}

/// iter-864's `fd --type f --type l --hidden --exclude .git`: ignore files kept, hidden shown.
fn walker(root: &Path) -> ignore::Walk {
    let mut walk = ignore::WalkBuilder::new(root);
    walk.hidden(false).filter_entry(|e| e.file_name() != ".git");
    walk.build()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefetch_coalesces_switches_and_bounds_cached_rows() {
        let mut lists = Listings::default();
        let folder = |s: &str| At {
            dir: s.into(),
            host: Some("hub1".into()),
        };
        let file = || Item::file(Path::new("/p"), "/p/foo".into());
        assert!(lists.start(&folder("a")));
        assert!(!lists.start(&folder("a")));
        lists.store(folder("b"), vec![file(), file()], 3);
        assert!(!lists.start(&folder("b")));
        lists.store(folder("c"), vec![file(), file()], 3);
        assert_eq!(lists.kept.len(), 1);
        assert_eq!(lists.kept[0].0, folder("c"));
        lists.store(folder("d"), vec![file(); 4], 3);
        assert_eq!(lists.kept.len(), 1);
    }

    fn paths(v: &[&str]) -> Vec<PathBuf> {
        v.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn nested_and_repeated_projects_are_walked_once() {
        let got = outermost(paths(&["/s/a/b", "/s/a", "/s/c", "/s/a", "/s/ab"]));
        assert_eq!(got, paths(&["/s/a", "/s/c", "/s/ab"]));
    }

    #[test]
    fn the_walk_respects_gitignore() {
        let dir = std::env::temp_dir().join(format!("valerie-pick-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join(".git")).unwrap();
        std::fs::create_dir_all(dir.join("target")).unwrap();
        std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
        std::fs::write(dir.join("main.rs"), "").unwrap();
        std::fs::write(dir.join("target/out"), "").unwrap();
        let (tx, rx) = futures::channel::mpsc::unbounded();
        walk(vec![dir.clone()], HashSet::new(), tx);
        let mut got: Vec<String> = futures::executor::block_on_stream(rx)
            .flatten()
            .map(|it| it.label)
            .collect();
        got.sort();
        assert_eq!(got, [".gitignore", "main.rs"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_window_here_walks_its_folders_project_and_one_elsewhere_none() {
        let dir = std::env::temp_dir().join(format!("valerie-win-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("repo/.git")).unwrap();
        std::fs::create_dir_all(dir.join("repo/src")).unwrap();
        let src = dir.join("repo/src").display().to_string();
        let agents = || vec![dir.display().to_string()];
        assert_eq!(window_roots(Some(&src), None, agents()), [dir.join("repo")]);
        assert_eq!(
            window_roots(Some(&src), Some("hub1"), agents()),
            Vec::<PathBuf>::new()
        );
        assert_eq!(
            window_roots(None, None, agents()),
            std::slice::from_ref(&dir)
        );
        let home = std::env::var("HOME").unwrap_or_default();
        assert_eq!(
            window_roots(Some("~"), None, agents()),
            [project_root(Path::new(&home))]
        );
        let plain = dir.display().to_string();
        assert_eq!(
            window_roots(Some(&plain), None, Vec::new()),
            std::slice::from_ref(&dir)
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
