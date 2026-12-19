//! An editor that took a terminal's place (`nvim FILE`, shim/host.rs) as the shell's: its asks and writes answered as the editor column's, its splits stepped through before the columns, and the one the keys are in found for the picker, the viewer and the files column.

use std::path::Path;

use gpui::{App, Context, Entity, Focusable, Subscription, WeakEntity, Window};

use super::keymap::Action;
use super::remote_open::{Place, place};
use super::strip::ColId;
use super::view::Shell;
use crate::editor::view::EditorView;
use crate::shim::host::{Asked, TermHost, Written};

/// nvim's name for each way Alt-h/j/k/l goes.
const WAYS: [(&str, Action); 4] = [
    ("h", Action::FocusLeft),
    ("j", Action::NextWindow),
    ("k", Action::PrevWindow),
    ("l", Action::FocusRight),
];

impl Shell {
    /// What the editors over this terminal ask and write.
    pub(super) fn takeover_subs(
        host: &Entity<TermHost>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> [Subscription; 2] {
        [
            cx.subscribe_in(host, window, |this, _, Asked(editor, ask), window, cx| {
                this.editor_ask(editor, ask, window, cx);
            }),
            cx.subscribe(host, |this, _, Written(path), cx| {
                this.wrote(None, path, cx)
            }),
        ]
    }

    /// The editor the keys are in: the one over the focused terminal, else the editor column.
    pub(super) fn shown_editor(&self, cx: &App) -> Option<(ColId, Entity<EditorView>)> {
        let over = self.editor_over(self.strip.focused(), cx);
        over.or_else(|| self.editor.clone())
    }

    /// Alt-h/j/k/l in an editor with splits (iter-864): its split that way first. A terminal or
    /// an agent column, or an editor without splits, switches at once.
    pub(super) fn split_first(&self, action: Action, window: &Window, cx: &App) -> bool {
        let way = WAYS.iter().find(|w| w.1 == action);
        let editor = self.shown_editor(cx);
        let Some((way, (id, editor))) = way.zip(editor) else {
            return false;
        };
        let editor = editor.read(cx);
        let keys = id == self.strip.focused() && editor.focus_handle(cx).is_focused(window);
        keys && editor.to_split(way.0)
    }

    /// nvim had no split that way: the next column, or the window below or above.
    pub(super) fn past_split(&mut self, way: &str, window: &mut Window, cx: &mut Context<Self>) {
        match WAYS.iter().find(|w| w.0 == way) {
            Some((_, Action::NextWindow)) => self.step_window(1, window, cx),
            Some((_, Action::PrevWindow)) => self.step_window(-1, window, cx),
            Some((_, action)) => {
                self.strip.apply(*action);
                self.settle(window, cx);
            }
            None => {}
        }
    }

    /// The editor over column `id`'s terminal.
    pub(super) fn editor_over(&self, id: ColId, cx: &App) -> Option<(ColId, Entity<EditorView>)> {
        let slot = self.sheets.iter().find(|s| s.id == id)?;
        let host = slot.sheet.view().downcast::<TermHost>().ok()?;
        Some((id, host.read(cx).shown_editor()?.clone()))
    }

    /// Opens `path` in the editor over a terminal that the files column came `from`; false: it
    /// came from elsewhere, or that editor is gone.
    pub(super) fn open_back(
        &mut self,
        from: Option<&WeakEntity<EditorView>>,
        path: &Path,
        line: Option<u32>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(from) = from.filter(|_| matches!(place(path), Place::Editor)) else {
            return false;
        };
        let mut over = self.terms.iter().filter_map(|t| self.editor_over(t.0, cx));
        let Some((id, editor)) = over.find(|(_, e)| *from == e.downgrade()) else {
            return false;
        };
        editor.read(cx).open_file(path, line);
        self.strip.focus(id);
        self.settle(window, cx);
        true
    }
}
