//! The repository of the editor's file, for its header (iter-864: the branch and change counts after the path): followed while the file is shown, read again when nvim writes; none for a file on another machine.

use std::path::{Path, PathBuf};

use gpui::{Context, Task};

use super::view::EditorView;
use crate::git::status::GitStatus;
use crate::git::watch::{self, Watch};

#[derive(Default)]
pub struct Repo {
    dir: PathBuf,
    pub status: Option<GitStatus>,
    /// nvim wrote a file: the counts are to be read again.
    pub stale: bool,
    _watch: Option<(Watch, Task<()>)>,
}

impl EditorView {
    /// Follows the shown file's folder; nothing happens while it stays the same and unwritten.
    pub(super) fn follow_repo(&mut self, cx: &mut Context<Self>) {
        let dir = self.notes.path().and_then(|p| Path::new(p).parent());
        let Some(dir) = dir.filter(|_| self.host.is_none()) else {
            return;
        };
        if !std::mem::take(&mut self.repo.stale) && dir == self.repo.dir {
            return;
        }
        let dir = dir.to_path_buf();
        let (watch, rx) = watch::watch(&dir.to_string_lossy());
        if watch.is_none() {
            self.repo.status = None;
        }
        self.repo.dir = dir;
        self.repo._watch = watch.map(|w| {
            let feed = crate::feed::feed(rx, cx, |v: &mut Self, git, cx| {
                v.repo.status = Some(git);
                cx.notify();
            });
            (w, feed)
        });
    }
}
