//! The empty window in the shell: drawn on a stage with no column in a window on this machine,
//! its keys taken before the window's (`empty::keys`), a picked row opened as the picker opens a
//! file.

use std::path::PathBuf;
use std::rc::Rc;

use gpui::{Context, Div, InteractiveElement, Keystroke, Window};

use super::overlay::Overlay;
use super::view::Shell;
use crate::empty::keys::{self, MAX_ROWS, Out};
use crate::empty::view::list;
use crate::picker::item::Kind;
use crate::picker::view::Mode;
use crate::theme::Theme;

impl Shell {
    /// Whether the shown window is empty and on this machine.
    pub(super) fn empty_here(&self, cx: &gpui::App) -> bool {
        self.strip.ids().next().is_none() && self.window_host(cx).is_none()
    }

    fn empty_rows() -> Vec<PathBuf> {
        let mut rows = crate::picker::recent_files::recent();
        rows.truncate(MAX_ROWS);
        rows
    }

    /// The recent files over the stage, while the window is empty here.
    /// Holds the keys (nothing else can: no column is shown), so `empty_key` hears them.
    pub(super) fn empty_el(
        &mut self,
        theme: &Theme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.empty_here(cx) {
            return None;
        }
        if self.overlay.is_none() && !self.empty_focus.contains_focused(window, cx) {
            cx.defer_in(window, |this, window, cx| {
                window.focus(&this.empty_focus, cx);
            });
        }
        let rows = Self::empty_rows();
        self.empty_sel = self.empty_sel.min(rows.len().saturating_sub(1));
        let this = cx.entity().downgrade();
        let open = Rc::new(move |i, window: &mut Window, cx: &mut gpui::App| {
            let _ = this.update(cx, |this, cx| this.empty_open(i, window, cx));
        });
        Some(list(&rows, self.empty_sel, theme, open).track_focus(&self.empty_focus))
    }

    /// A plain key on the empty window: true when the list took it.
    pub(super) fn empty_key(
        &mut self,
        k: &Keystroke,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let m = &k.modifiers;
        let plain = !(m.control || m.alt || m.platform || m.function);
        if !plain || self.overlay.is_some() || !self.empty_here(cx) {
            return false;
        }
        let typed = k.key_char.as_deref().filter(|c| *c == "/" || *c == "-");
        let key = typed.unwrap_or(k.key.as_str());
        let n = Self::empty_rows().len();
        match keys::key(key, self.empty_sel, n) {
            Some(Out::Select(i)) => self.empty_sel = i,
            Some(Out::Open(i)) => self.empty_open(i, window, cx),
            Some(Out::Find) => self.empty_find(window, cx),
            Some(Out::Files) => self.open_files(window, cx),
            None => return false,
        }
        cx.notify();
        true
    }

    fn empty_open(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = Self::empty_rows().into_iter().nth(i) else {
            return;
        };
        self.empty_sel = 0;
        crate::picker::recent_files::remember(&path);
        self.open_path(path, window, cx);
    }

    /// `/`: the go-to sheet narrowed to files.
    fn empty_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.open_picker(Mode::Anything, window, cx);
        if let Some(Overlay::Picker { view, .. }) = &self.overlay {
            view.update(cx, |v, cx| v.narrow(Kind::File, cx));
        }
    }
}
