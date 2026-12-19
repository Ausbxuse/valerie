//! The picker's `rg` I/O in the window's folder on the window's host: each new `*` query drops
//! the running search and its rows and starts the next; a window on another host lists that
//! host's files; the rows streamed into the sheet.

use std::collections::HashSet;
use std::path::PathBuf;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{AppContext, Context, Task};

use super::files;
use super::git::At;
use super::grep::{self, Job};
use super::item::{Item, Kind, scope};
use super::view::PickerView;

/// Where grep searches, and the search running.
#[derive(Default)]
pub struct Grep {
    pub dir: Option<PathBuf>,
    pub host: Option<String>,
    words: String,
    running: Option<(Job, Task<()>)>,
    /// The listing of the host's files.
    listing: Option<(Job, Task<()>)>,
}

impl PickerView {
    /// The window's folder and host, for `*` and the git scopes; another host's files are
    /// listed from there when `listed`.
    pub fn look_in(
        &mut self,
        dir: Option<PathBuf>,
        host: Option<String>,
        listed: bool,
        cx: &mut Context<Self>,
    ) {
        if let (Some(dir), Some(host), true) = (&dir, &host, listed) {
            let at = At {
                dir: dir.clone(),
                host: Some(host.clone()),
            };
            let (tx, rx) = futures::channel::mpsc::unbounded();
            let (job, complete) = files::there(dir, host, tx);
            self.grep.listing = Some((job, self.take_files(at, rx, complete, cx)));
        }
        self.git.at = dir.clone().map(|dir| At {
            dir,
            host: host.clone(),
        });
        (self.grep.dir, self.grep.host) = (dir, host);
    }

    /// Open on the cached listing, then replace it only after a successful refresh.
    /// With no cache, stream each batch straight to the picker.
    fn take_files(
        &mut self,
        at: At,
        mut rx: UnboundedReceiver<Vec<Item>>,
        complete: grep::Complete,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let had = files::kept(&at);
        if let Some(files) = &had {
            self.state.extend(files.as_ref().clone());
        }
        cx.spawn(async move |this, cx| {
            let mut all = Vec::new();
            while let Some(mut batch) = rx.next().await {
                while let Ok(more) = rx.try_recv() {
                    batch.extend(more);
                }
                if had.is_some() {
                    all.extend(batch);
                    continue;
                }
                if all.len() <= files::CACHE_ROWS {
                    let take = batch.len().min(files::CACHE_ROWS + 1 - all.len());
                    all.extend_from_slice(&batch[..take]);
                }
                let alive = this.update(cx, |v, cx| {
                    v.state.extend(batch);
                    cx.notify();
                });
                if alive.is_err() {
                    return;
                }
            }
            if complete.await.is_err() {
                return;
            }
            let update = cx
                .background_spawn(async move {
                    if let Some(old) = had {
                        if same_files(&old, &all) {
                            return None;
                        }
                        if all.len() <= files::CACHE_ROWS {
                            files::keep(at, all.clone());
                        } else {
                            files::keep(at, Vec::new());
                        }
                        return Some(all);
                    }
                    files::keep(at, all);
                    None
                })
                .await;
            if let Some(rows) = update {
                let _ = this.update(cx, |v, cx| {
                    v.state.refresh_files(rows);
                    cx.notify();
                });
            }
        })
    }

    /// The query may have changed: a new `*` query searches afresh, any other stops the search.
    pub(super) fn follow_grep(&mut self, cx: &mut Context<Self>) {
        let words = match scope(&self.state.query) {
            (Some(Kind::Grep), rest) => rest.to_string(),
            _ => String::new(),
        };
        if words == self.grep.words {
            return;
        }
        self.grep.running = None;
        self.state.drop_kind(Kind::Grep);
        self.grep.words = words.clone();
        let Some(dir) = self.grep.dir.clone().filter(|_| !words.is_empty()) else {
            return;
        };
        let (tx, rx) = futures::channel::mpsc::unbounded();
        let job = grep::run(dir, self.grep.host.clone(), &words, tx);
        self.grep.running = Some((job, take_rows(rx, cx)));
    }
}

/// Puts the rows into the sheet as they come, every batch waiting at once.
fn take_rows(mut rx: UnboundedReceiver<Vec<Item>>, cx: &mut Context<PickerView>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        while let Some(mut batch) = rx.next().await {
            while let Ok(more) = rx.try_recv() {
                batch.extend(more);
            }
            let alive = this.update(cx, |v, cx| {
                v.state.extend(batch);
                cx.notify();
            });
            if alive.is_err() {
                return;
            }
        }
    })
}

/// rg can walk the same tree in different orders. Preserve the current order in that case.
fn same_files(old: &[Item], rows: &[Item]) -> bool {
    if old.len() != rows.len() {
        return false;
    }
    if old == rows {
        return true;
    }
    fn path_of(item: &Item) -> &std::path::Path {
        match &item.go {
            super::item::Go::File(path) => path.as_path(),
            _ => unreachable!("only file listings"),
        }
    }
    let seen: HashSet<_> = old.iter().map(path_of).collect();
    rows.iter().map(path_of).all(|p| seen.contains(p))
}
