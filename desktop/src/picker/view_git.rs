//! The picker's git I/O: a git scope's rows read when the query enters it (dropped when it
//! leaves), the selected row's patch or log fetched once and drawn as the thread's diff cards, a
//! commit's or a stash's Enter opening its patch, a branch's Enter asking first, then checking it out.

use std::collections::HashMap;
use std::path::PathBuf;

use gpui::{AppContext, Context, Div, div, prelude::*, px};
use valerie_proto::{Change, Diff, DiffLine};

use super::git::{self, At};
use super::git_diff;
use super::item::{Go, Item, Kind};
use super::view::{PickerEvent, PickerView};
use crate::agents::{copy::Copied, diff::card};
use crate::fonts;
use crate::theme::{Theme, size};
use crate::warm::{self, Kept};

/// A git scope's repository (its top level) and rows.
type Listed = (Option<PathBuf>, Vec<Item>);

/// Each folder's git scopes as last read: what they open with.
static ROWS: Kept<(At, Kind), Listed> = Kept::empty();

/// A row's preview: the lines above the files (a commit's author and message), the files.
type Shown = (Vec<String>, Vec<(String, Diff)>);

/// The git scope loaded, its repository's top level, the previews, the branch asked about.
#[derive(Default)]
pub struct Git {
    pub at: Option<At>,
    loaded: Option<Kind>,
    /// Its rows are still to come.
    pub(super) awaited: bool,
    top: Option<PathBuf>,
    shown: HashMap<String, Option<Shown>>,
    copied: Copied,
    /// The branch whose Enter asked, and what the sheet says about it (`Err`: git's refusal).
    pub ask: Option<(String, Result<String, String>)>,
}

fn is_git(k: Option<Kind>) -> bool {
    matches!(
        k,
        Some(Kind::Change | Kind::Commit | Kind::Branch | Kind::Stash)
    )
}

impl PickerView {
    /// The query or the selection may have moved: load the scope's rows, preview the new row.
    pub(super) fn follow_git(&mut self, cx: &mut Context<Self>) {
        let scope = self.state.scope().filter(|k| is_git(Some(*k)));
        if scope != self.git.loaded {
            if let Some(k) = self.git.loaded.take() {
                self.state.drop_kind(k);
                self.git.awaited = false;
            }
            if let (Some(k), Some(at)) = (scope, self.git.at.clone()) {
                self.git.loaded = Some(k);
                self.load(k, at, cx);
            }
        }
        self.fetch_preview(cx);
    }

    fn load(&mut self, kind: Kind, at: At, cx: &mut Context<Self>) {
        let key = (at.clone(), kind);
        let read = move || Ok(git::rows(&at, kind));
        let had = warm::open(&ROWS, key, read, cx, move |v: &mut Self, fresh, cx| {
            if v.git.loaded == Some(kind) {
                v.git_rows(kind, fresh.unwrap_or_default(), cx);
            }
        });
        self.git.awaited = true;
        if let Some(had) = had {
            self.git_rows(kind, had, cx);
        }
    }

    fn git_rows(&mut self, kind: Kind, (top, rows): Listed, cx: &mut Context<Self>) {
        self.git.awaited = false;
        self.git.top = top;
        self.state.replace(kind, rows);
        self.fetch_preview(cx);
    }

    fn fetch_preview(&mut self, cx: &mut Context<Self>) {
        let Some(it) = self.state.selected().filter(|it| is_git(Some(it.kind))) else {
            return;
        };
        let (go, kind) = (it.go.clone(), it.kind);
        let (Some(at), Some(top)) = (self.git.at.clone(), self.git.top.clone()) else {
            return;
        };
        let key = format!("{go:?}");
        if self.git.shown.contains_key(&key) {
            return;
        }
        self.git.shown.insert(key.clone(), None);
        let job = cx.background_spawn(async move { shown(&at, &top, kind, &go) });
        cx.spawn(async move |this, cx| {
            let s = job.await;
            let _ = this.update(cx, |v, cx| {
                v.git.shown.insert(key, Some(s));
                cx.notify();
            });
        })
        .detach();
    }

    /// Enter on a git row; false: not one (the sheet picks it as usual).
    pub(super) fn pick_git(&mut self, item: &Item, cx: &mut Context<Self>) -> bool {
        let Some(at) = self.git.at.clone() else {
            return false;
        };
        match &item.go {
            Go::Commit(_) | Go::Stash(_) => {
                let (go, kind) = (item.go.clone(), item.kind);
                let job = cx.background_spawn(async move { git::patch_file(&at, &go) });
                cx.spawn(async move |this, cx| {
                    let file = job.await;
                    let _ = this.update(cx, |_, cx| match file {
                        Ok(f) => cx.emit(PickerEvent::Picked(Item::new(
                            kind,
                            String::new(),
                            String::new(),
                            Go::File(f),
                        ))),
                        Err(_) => cx.emit(PickerEvent::Dismiss),
                    });
                })
                .detach();
            }
            Go::Branch(b) => self.ask_checkout(b.clone(), at, cx),
            _ => return false,
        }
        true
    }

    /// iter-864: the first Enter on a branch asks, the second (on the same branch) checks it out;
    /// git's refusal stays in the sheet.
    fn ask_checkout(&mut self, branch: String, at: At, cx: &mut Context<Self>) {
        if !matches!(&self.git.ask, Some((b, Ok(_))) if *b == branch) {
            let note = format!("Enter again to check out {branch}");
            self.git.ask = Some((branch, Ok(note)));
            return cx.notify();
        }
        let b = branch.clone();
        let job = cx.background_spawn(async move { git::checkout(&at, &b) });
        cx.spawn(async move |this, cx| {
            let done = job.await;
            let _ = this.update(cx, |v, cx| match done {
                Ok(()) => cx.emit(PickerEvent::Dismiss),
                Err(e) => {
                    v.git.ask = Some((branch, Err(format!("git: {e}"))));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The selected git row's preview column: its files as diff cards, a commit's message first.
    pub(super) fn git_preview(&self, t: &Theme) -> Option<Div> {
        let it = self.state.selected().filter(|it| is_git(Some(it.kind)))?;
        let shown = self.git.shown.get(&format!("{:?}", it.go));
        let shown = shown.and_then(Option::as_ref);
        let ask = self
            .git
            .ask
            .as_ref()
            .filter(|(b, _)| it.go == Go::Branch(b.clone()));
        let ask = ask.map(|(_, note)| match note {
            Ok(n) => div().text_color(t.accent).child(n.clone()),
            Err(e) => div().text_color(t.red).child(e.clone()),
        });
        let (head, files) = shown.map_or((&[][..], &[][..]), |(h, f)| (&h[..], &f[..]));
        let head = head
            .iter()
            .map(|l| div().min_h(px(size::CODE_LINE())).child(l.clone()));
        let cards = files
            .iter()
            .enumerate()
            .map(|(n, (name, d))| card(&format!("git-{n}"), name, d, t, &self.git.copied));
        Some(
            super::sheet::side(t)
                .gap(px(size::cp(8.0)))
                .font_family(fonts::SANS)
                .children(ask)
                .children(head)
                .children(cards),
        )
    }
}

/// What the row's preview shows, from git on the window's machine.
fn shown(at: &At, top: &std::path::Path, kind: Kind, go: &Go) -> Shown {
    let Some(args) = git::preview_args(go, top) else {
        return Shown::default();
    };
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let text = at.git(&args).unwrap_or_else(|e| e);
    match (kind, go) {
        (Kind::Branch, Go::Branch(b)) => {
            let lines = text.lines().map(|l| DiffLine {
                change: Change::Same,
                text: l.into(),
            });
            let d = Diff {
                lines: lines.take(valerie_proto::agents::DIFF_LINES).collect(),
                ..Diff::default()
            };
            (Vec::new(), vec![(format!("{b} · log"), d)])
        }
        (Kind::Change, Go::File(p)) if text.trim().is_empty() => {
            let rel = p
                .strip_prefix(top)
                .unwrap_or(p)
                .to_string_lossy()
                .into_owned();
            let d = git_diff::added(&git::untracked(at, p, valerie_proto::agents::DIFF_LINES));
            (Vec::new(), vec![(rel, d)])
        }
        _ => git_diff::files(&text),
    }
}
