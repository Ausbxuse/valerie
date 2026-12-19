//! The files column's gpui view: keys to `nav`, listings and previews read on the background
//! executor and handed back, and `Open` / `Close` told to the shell.

use std::path::PathBuf;

use gpui::{
    App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Window, div, prelude::*,
};

use super::listing::read_dir;
use super::nav::{Nav, Out};
use super::order::Opts;
use super::preview::{self, Preview};
use crate::shell::column::{Column, Header};

/// The column asks the shell to open a file (editor or viewer), at a line when one was named.
pub struct OpenFile(pub PathBuf, pub Option<u32>);
/// `q` / Esc: the column asks to close.
pub struct Closed;

pub struct FilesView {
    pub(super) nav: Nav,
    focus: FocusHandle,
    /// The selected file's preview, once read.
    pub(super) preview: Option<(PathBuf, Preview)>,
    /// The list's first row on screen.
    pub(super) top: usize,
    /// Keys handed over from the editor before the folder was listed, played once it is.
    held: Vec<String>,
}

impl EventEmitter<OpenFile> for FilesView {}
impl EventEmitter<Closed> for FilesView {}

impl FilesView {
    /// The column on `dir`, ordered as the user's yazi.toml says.
    pub fn new(dir: PathBuf, cx: &mut Context<Self>) -> Self {
        Self::at(dir, None, cx)
    }

    /// The column on `dir` with `pick` (a name in it) selected once listed.
    pub fn at(dir: PathBuf, pick: Option<String>, cx: &mut Context<Self>) -> Self {
        let mut nav = Nav::new(dir.clone(), Opts::load());
        let _ = nav.go(dir.clone(), pick);
        let mut view = FilesView {
            nav,
            focus: cx.focus_handle(),
            preview: None,
            top: 0,
            held: Vec::new(),
        };
        view.list(vec![dir], cx);
        view
    }

    /// Keys typed while the editor handed the keyboard over (keytrans() notation), as typed
    /// here; held until the shown folder is listed.
    pub fn feed(&mut self, keys: &[String], cx: &mut Context<Self>) {
        self.held.extend_from_slice(keys);
        if !self.nav.dirs.contains_key(&self.nav.cwd) {
            return;
        }
        for k in std::mem::take(&mut self.held) {
            let Some((key, text)) = crate::editor::asks::key(&k) else {
                continue;
            };
            let out = self.nav.key(if key.is_empty() { &k } else { key }, text);
            self.apply(out, cx);
        }
    }

    /// The folder shown in the middle column.
    pub fn cwd(&self) -> &std::path::Path {
        &self.nav.cwd
    }

    fn list(&mut self, dirs: Vec<PathBuf>, cx: &mut Context<Self>) {
        for dir in dirs {
            let d = dir.clone();
            let job = cx.background_spawn(async move { read_dir(&d) });
            cx.spawn(async move |this, cx| {
                let listing = job.await;
                let _ = this.update(cx, |v, cx| {
                    let out = v.nav.loaded(dir, listing);
                    v.apply(out, cx);
                    if !v.held.is_empty() {
                        v.feed(&[], cx);
                    }
                });
            })
            .detach();
        }
    }

    fn apply(&mut self, out: Out, cx: &mut Context<Self>) {
        match out {
            Out::Load(dirs) => self.list(dirs, cx),
            Out::Open(path) => cx.emit(OpenFile(path, None)),
            Out::Close => cx.emit(Closed),
            Out::Draw | Out::Ignored => {}
        }
        self.read_preview(cx);
        cx.notify();
    }

    /// Reads the selected file's preview when it is not the one shown.
    fn read_preview(&mut self, cx: &mut Context<Self>) {
        let Some((entry, path)) = self.nav.selected() else {
            self.preview = None;
            return;
        };
        let shown = self.preview.as_ref().is_some_and(|(p, _)| *p == path);
        if entry.is_dir || entry.broken || shown {
            return;
        }
        let p = path.clone();
        let job = cx.background_spawn(async move { preview::read(&p) });
        cx.spawn(async move |this, cx| {
            let got = job.await;
            let _ = this.update(cx, |v, cx| {
                if v.nav.selected().is_some_and(|(_, now)| now == path) {
                    v.preview = Some((path, got));
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        if k.modifiers.alt || k.modifiers.control || k.modifiers.platform {
            return;
        }
        let out = self.nav.key(&k.key, k.key_char.as_deref());
        if out != Out::Ignored {
            cx.stop_propagation();
        }
        self.apply(out, cx);
    }

    /// The list's first row so the selection stays `SCROLLOFF` rows from either edge.
    pub(super) fn scroll_to(&mut self, rows: usize) {
        let off = super::SCROLLOFF.min(rows.saturating_sub(1) / 2);
        let sel = self.nav.sel;
        let max_top = self.nav.rows.len().saturating_sub(rows);
        if sel < self.top + off {
            self.top = sel.saturating_sub(off);
        } else if sel + off >= self.top + rows {
            self.top = (sel + off + 1).saturating_sub(rows);
        }
        self.top = self.top.min(max_top);
    }
}

impl Focusable for FilesView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Column for FilesView {
    fn header(&self, _: &App) -> Header {
        let place = match self.nav.selected() {
            Some((_, path)) => path.display().to_string(),
            None => self.nav.cwd.display().to_string(),
        };
        let mode = if self.nav.typing { "FLTR" } else { "YAZI" };
        Header {
            caps: Vec::new(),
            mode,
            place,
            state: None,
            ..Header::default()
        }
    }
}

impl Render for FilesView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("files")
            .key_context("Files")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .child(self.body(window))
    }
}
