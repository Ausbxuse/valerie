//! What the editor's keys ask of the shell (editor/asks.rs): `ga`/`gA` lines on the window's agent's composer as a card, `gx` a URL in the browser column or a file opened (on the window's host), `Space ff`/`fr`/`fg`/`b`/`/`… the picker (its editor scopes' rows asked of nvim, a picked row's place gone to) and `-` the files column taking the keyboard from nvim, `g?` the keys panel.

use std::path::PathBuf;

use gpui::{Context, Entity, Window};

use super::overlay::Overlay;
use super::strip::AGENT;
use super::view::Shell;
use crate::editor::asks::{self, Ask};
use crate::editor::view::EditorView;
use crate::files::view::FilesView;
use crate::picker::item::{Go, Kind};
use crate::picker::recent_files;
use crate::picker::view::Mode;

impl Shell {
    pub(super) fn editor_ask(
        &mut self,
        editor: &Entity<EditorView>,
        ask: &Ask,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match ask {
            Ask::Context {
                file,
                first,
                last,
                text,
                compose,
            } => {
                let at = match first == last {
                    true => format!("{file}:{first}"),
                    false => format!("{file}:{first}-{last}"),
                };
                let composer = self.agents.read(cx).composer.clone();
                composer.update(cx, |c, cx| c.quote(at.clone(), text.clone(), cx));
                self.sent_note(&at, cx);
                if *compose {
                    self.strip.focus(AGENT);
                    self.settle(window, cx);
                }
            }
            Ask::Open(target) if is_web(target) => {
                // the link's opener updates this shell: after this update
                let url = target.clone();
                window.defer(cx, move |w, cx| crate::browser::links::open(&url, w, cx));
            }
            Ask::Forward(file, text, line, col) => {
                self.forward(file, text, (*line, *col), window, cx);
            }
            Ask::Open(path) => self.open_path(path.into(), window, cx),
            Ask::Overlay(asks::Overlay::Pane(path), ahead, reply) => {
                self.pane_handoff(path.into(), (editor, ahead), window, cx);
                editor.read(cx).handed(reply.clone());
            }
            Ask::Overlay(asks::Overlay::Recent(list), ahead, reply) => {
                let rows = recent_files::recent_rows(list.clone(), self.window_host(cx).as_deref());
                self.open_picker_on(Mode::Recent, rows, window, cx);
                self.feed_overlay(ahead, cx);
                editor.read(cx).handed(reply.clone());
            }
            Ask::Overlay(kind, ahead, reply) => {
                let (mode, word) = match kind {
                    asks::Overlay::Grep(word) => (Mode::Grep, word.as_str()),
                    asks::Overlay::Scope(name) => (Mode::scope(name), ""),
                    _ => (Mode::Files, ""),
                };
                self.open_picker(mode, window, cx);
                let word: Vec<String> = word.chars().map(String::from).collect();
                self.feed_overlay(&word, cx);
                self.feed_overlay(ahead, cx);
                editor.read(cx).handed(reply.clone());
            }
            Ask::Typeahead(keys) => self.feed_overlay(keys, cx),
            Ask::Keys => self.toggle_keys(window, cx),
            Ask::Edge(way) => self.past_split(way, window, cx),
            Ask::Rows(name, args) => {
                if let Some(Overlay::Picker { view, .. }) = &self.overlay {
                    view.update(cx, |v, cx| v.nvim_rows(name, args, cx));
                }
            }
        }
    }

    /// The picker wants an editor scope's rows: the window's editor is asked (none: no rows).
    pub(super) fn want_rows(&mut self, name: &str, cx: &mut Context<Self>) {
        // a PDF viewer focused: its outline is the symbols scope (iter-864's TOC picker)
        if name == "symbols"
            && let Some(rows) = self.outline_rows(cx)
            && let Some(Overlay::Picker { view, .. }) = &self.overlay
        {
            return view.update(cx, |v, cx| v.own_rows(Kind::Symbol, rows, cx));
        }
        if let Some((_, ed)) = self.shown_editor(cx) {
            ed.read(cx).pick(name);
        }
    }

    fn forward(
        &mut self,
        file: &str,
        text: &str,
        at: (usize, usize),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !file.ends_with(".typ") && !file.ends_with(".tex") {
            return;
        }
        if self.viewer.as_ref().is_some_and(|v| v.2 != file) {
            self.toggle_viewer(window, cx);
        }
        if self.viewer.is_none() {
            self.pending_search = Some((file.into(), text.into(), at));
            return self.toggle_viewer(window, cx);
        }
        if let Some((_, viewer, _)) = self.viewer.as_ref().filter(|v| v.2 == file) {
            viewer.update(cx, |v, cx| v.locate(text.to_string(), at.0, at.1, cx));
        }
    }

    pub(super) fn quickfix(
        &mut self,
        rows: &[crate::picker::item::Item],
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shown_editor(cx).is_none()
            && let Some((Some(path), line, _)) = rows.first().and_then(|it| it.go.place())
        {
            self.edit(path, self.window_host(cx), Some(line), window, cx);
        }
        if let Some((id, editor)) = self.shown_editor(cx) {
            self.strip.focus(id);
            self.settle(window, cx);
            editor.read(cx).quickfix(rows);
        }
    }

    /// A picked editor row: the editor column focused, at the line, the help tag, or the keys typed.
    pub(super) fn editor_go(&mut self, go: Go, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, ed)) = self.shown_editor(cx) else {
            return;
        };
        self.strip.focus(id);
        self.settle(window, cx);
        let ed = ed.read(cx);
        match go {
            Go::BufLine(line, col) => ed.pick_line(line, col),
            Go::Help(tag) => ed.help(&tag),
            Go::Keys(keys) => ed.send(&keys),
            Go::Media(path) => ed.embed(&path),
            _ => {}
        }
    }

    /// `-`: the files column at `path` (a file selected in its folder), here only (iter-864).
    fn pane_handoff(
        &mut self,
        path: PathBuf,
        (from, ahead): (&Entity<EditorView>, &[String]),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.window_host(cx).is_some() {
            return;
        }
        let (dir, pick) = match path.is_dir() {
            true => (path, None),
            false => {
                let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
                (path.parent().map(PathBuf::from).unwrap_or(path), name)
            }
        };
        let files = self.open_files_at(dir, (pick, Some(from.downgrade())), window, cx);
        files.update(cx, |f, cx| f.feed(ahead, cx));
    }

    /// Keys typed while nvim handed the keyboard over, to the picker or files column it went to.
    fn feed_overlay(&mut self, keys: &[String], cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        if let Some(Overlay::Picker { view, .. }) = &self.overlay {
            return view.update(cx, |v, cx| v.feed(keys, cx));
        }
        let focused = self.strip.focused();
        let slot = self.sheets.iter().find(|s| s.id == focused);
        if let Some(files) = slot.and_then(|s| s.sheet.view().downcast::<FilesView>().ok()) {
            files.update(cx, |f, cx| f.feed(keys, cx));
        }
    }
}

/// A web address (a scheme the browser takes, or a bare `www.` host).
fn is_web(s: &str) -> bool {
    ["http://", "https://", "www.", "file://"]
        .iter()
        .any(|p| s.starts_with(p))
}
