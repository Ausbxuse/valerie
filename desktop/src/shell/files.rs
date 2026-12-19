//! File columns: a picked file opens in the editor column (one nvim, a buffer per file; it closes
//! when nvim quits) or, when a viewer shows it, in a viewer column; Alt-v opens or closes a viewer
//! beside the editor's PDF or typst file, which reloads when the editor writes it. The files
//! column (yazi) opens on the editor's folder, else the window's, and opens what Enter picks.

use std::path::{Path, PathBuf};

use gpui::{App, Context, Entity, WeakEntity, Window, prelude::*};

use super::column::{Column, Header};
use super::remote_open::{Place, place};
use super::view::Shell;
use crate::editor::view::{EditorView, Exited, Wrote};
use crate::files::view::{Closed, FilesView, OpenFile};
use crate::viewers::view::ViewerView;
use crate::viewers::{Kind, kind_of};

/// An editor's and a viewer's width, as a share of the window.
const SHARE: f32 = 0.5;

impl Column for EditorView {
    fn header(&self, _: &App) -> Header {
        let cmdline = self.screen.ext.cmdline.is_some();
        Header {
            mode: self.mode_word(),
            notes: crate::editor::chrome::words(&self.screen.ext),
            // the command line leaves only its word here (its text is at the page's foot)
            ..match cmdline {
                true => Header::default(),
                false => Header {
                    place: shown_file(self)
                        .map(|f| on_host(f, self.host.as_deref()))
                        .unwrap_or_default(),
                    caps: self.caps(),
                    git: self.repo.status.clone(),
                    tally: self.tally(),
                    ..Header::default()
                },
            }
        }
    }

    /// nvim's current buffer holds unsaved edits.
    fn unsaved(&self, _: &App) -> bool {
        let (buffers, current) = self.buffers();
        buffers.iter().any(|b| b.nr == current && b.modified)
    }

    /// iter-864's buffer icon: a note or a typeset source reads, anything else a file.
    fn icon(&self, _: &App) -> &'static str {
        match shown_file(self) {
            Some(f) if [".md", ".typ", ".tex"].iter().any(|e| f.ends_with(e)) => "read",
            _ => "file",
        }
    }
}

/// A path as a header writes it: `· host` after it on another machine (a terminal's, a viewer's).
fn on_host(path: String, host: Option<&str>) -> String {
    match host {
        Some(host) => format!("{path} · {host}"),
        None => path,
    }
}

/// The file in the editor's current buffer.
pub(super) fn shown_file(editor: &EditorView) -> Option<String> {
    let (buffers, current) = editor.buffers();
    let buf = buffers.iter().find(|b| b.nr == current)?;
    (!buf.path.is_empty()).then(|| buf.path.clone())
}

impl Shell {
    pub(super) fn open_path(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_path_at(path, None, window, cx);
    }

    /// Opens `path` (the editor at `line`): on the window's host when it is another machine.
    pub(super) fn open_path_at(
        &mut self,
        path: PathBuf,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(host) = self.window_host(cx) {
            return self.open_remote(host, path, line, window, cx);
        }
        match place(&path) {
            Place::Viewer => {
                self.open_viewer(path, window, cx);
            }
            Place::Editor => self.edit(path, None, line, window, cx),
        }
    }

    /// A viewer column on a file here.
    pub(super) fn open_viewer(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<ViewerView> {
        let viewer = ViewerView::open(path.clone(), window, cx);
        let subs = self.viewer_subs(&viewer, window, cx);
        let id = self.open(Box::new(viewer.clone()), SHARE, subs, window, cx);
        self.viewers.push((id, path));
        viewer
    }

    /// The file in the editor running on `host` (this machine for `None`), started if needed.
    pub(super) fn edit(
        &mut self,
        path: PathBuf,
        host: Option<String>,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if host.is_none() {
            crate::picker::recent_files::remember(&path);
        }
        let open = [self.shown_editor(cx), self.editor.clone()];
        let open = open.into_iter().flatten();
        if let Some((id, editor)) = open.into_iter().find(|(_, e)| e.read(cx).host == host) {
            editor.read(cx).open_file(&path, line);
            self.strip.focus(id);
            return self.settle(window, cx);
        }
        let on = host.clone();
        let editor = cx.new(|cx| EditorView::open(&path, line, (host, None), window, cx));
        let exited = cx.subscribe_in(&editor, window, |this, ed, _: &Exited, window, cx| {
            this.close_view(ed.entity_id(), window, cx);
        });
        let wrote = cx.subscribe(&editor, move |this, _, Wrote(path), cx| {
            this.wrote(on.as_ref(), path, cx);
        });
        let asks = cx.subscribe_in(&editor, window, Shell::editor_ask);
        let subs = vec![exited, wrote, asks];
        let id = self.open(Box::new(editor.clone()), SHARE, subs, window, cx);
        self.editor = Some((id, editor));
    }

    /// An editor on `host` wrote `path`: a viewer of it beside shows it again.
    pub(super) fn wrote(&mut self, host: Option<&String>, path: &str, cx: &mut Context<Self>) {
        let Some(viewer) = self.viewer.as_ref().filter(|v| v.2 == path) else {
            return;
        };
        let viewer = viewer.1.clone();
        match host {
            Some(host) => self.refetch_beside(host.clone(), viewer, path, cx),
            None => viewer.update(cx, |v, cx| v.reload(cx)),
        }
    }

    pub(super) fn toggle_viewer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, ..)) = self.viewer.take() {
            self.strip.close(id);
            return self.settle(window, cx);
        }
        let Some((id, editor)) = self.shown_editor(cx) else {
            return;
        };
        let editor = editor.read(cx);
        let file = shown_file(editor).filter(|_| self.strip.focused() == id);
        let Some(file) = file.filter(|f| {
            f.ends_with(".tex") || matches!(kind_of(Path::new(f)), Some(Kind::Pdf | Kind::Typst))
        }) else {
            return;
        };
        match editor.host.clone() {
            Some(host) => self.view_beside_remote(host, file, window, cx),
            None => self.show_beside(file.clone().into(), file, None, window, cx),
        }
    }

    /// The viewer beside the editor on `path`, the editor's `file` (kept from `host`).
    pub(super) fn show_beside(
        &mut self,
        path: PathBuf,
        file: String,
        host: Option<(PathBuf, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewer = ViewerView::open(path, window, cx);
        if let Some((kept, host)) = host {
            viewer.update(cx, |v, _| v.on_host(kept, host));
        }
        let subs = self.viewer_subs(&viewer, window, cx);
        let id = self.open(Box::new(viewer.clone()), SHARE, subs, window, cx);
        if let Some((wanted, text, at)) = self.pending_search.take()
            && wanted == file
        {
            viewer.update(cx, |v, cx| v.locate(text, at.0, at.1, cx));
        }
        self.viewer = Some((id, viewer, file));
    }

    /// The folder of the file in the editor on `host` (none when the editor runs elsewhere).
    pub(super) fn editor_dir(&self, host: Option<&str>, cx: &App) -> Option<PathBuf> {
        let (_, editor) = self
            .shown_editor(cx)
            .filter(|(_, e)| e.read(cx).host.as_deref() == host)?;
        let file = shown_file(editor.read(cx))?;
        Path::new(&file).parent().map(Path::to_path_buf)
    }

    /// The files column on `VALERIE_FILES`, else the editor's file's folder, else the window's;
    /// none in a window on another host (its files are there, iter-864).
    pub(super) fn open_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.window_host(cx).is_some() {
            return;
        }
        let editor = self
            .shown_editor(cx)
            .and_then(|(_, e)| shown_file(e.read(cx)));
        let dir = std::env::var_os("VALERIE_FILES")
            .map(PathBuf::from)
            .or_else(|| editor.and_then(|f| Path::new(&f).parent().map(Path::to_path_buf)))
            .or_else(|| self.window_dir(cx).map(PathBuf::from))
            .filter(|d| d.is_dir())
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| "/".into());
        self.open_files_at(dir, (None, None), window, cx);
    }

    /// The files column on `dir` with `pick` selected; what it opens goes back to the editor it
    /// came `from` (the editor's hand-off: `-`).
    pub(super) fn open_files_at(
        &mut self,
        dir: PathBuf,
        (pick, from): (Option<String>, Option<WeakEntity<EditorView>>),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<FilesView> {
        let files = cx.new(|cx| FilesView::at(dir, pick, cx));
        let open = cx.subscribe_in(
            &files,
            window,
            move |this, _, OpenFile(path, line), window, cx| {
                if this.open_back(from.as_ref(), path, *line, window, cx) {
                    return;
                }
                this.open_path_at(path.clone(), *line, window, cx);
            },
        );
        let closed = cx.subscribe_in(&files, window, |this, f, _: &Closed, window, cx| {
            this.close_view(f.entity_id(), window, cx);
        });
        self.open(
            Box::new(files.clone()),
            SHARE,
            vec![open, closed],
            window,
            cx,
        );
        files
    }
}
