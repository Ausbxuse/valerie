//! The C-f prefix from every column, as iter-864's global prefix: in a column that is not a
//! terminal (the agent's in insert and normal mode, the editor, files, the browser, todos) the
//! user's tmux prefix arms the terminals' prefix table for `PREFIX_TIMEOUT`, and the next key runs
//! its window action (`C-f c` a new terminal, `C-f ;` the column before, `C-f ?` the keys);
//! `C-f C-f` hands the column its own C-f. A terminal runs the prefix itself.

use std::time::Instant;

use gpui::{Context, KeyDownEvent, Window};

use super::strip::AGENT;
use super::view::Shell;
use crate::term::modes::PREFIX_TIMEOUT;
use crate::term::prefix::Bound;
use crate::term::prefix_keys::{Prefix, prefix};

/// The prefix's state: when it was armed, and a C-f on its way to the column.
#[derive(Default)]
pub struct GlobalPrefix {
    armed: Option<Instant>,
    literal: bool,
}

impl GlobalPrefix {
    /// When it was armed, while it is (the focused column's header shows PRFX).
    pub fn armed(&self) -> Option<Instant> {
        self.armed
    }
}

impl Shell {
    /// The window's first look at a key: true when the prefix took it.
    pub(super) fn prefix_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.prefix.literal || !self.prefix_here(window, cx) {
            return false;
        }
        let bound = prefix(&crate::term::input::key(ev));
        if self.prefix.armed.take().is_some() {
            match bound {
                Some(Bound::Act(Prefix::Window(a))) => self.run(a, window, cx),
                Some(Bound::Act(Prefix::PassThrough)) => self.pass_prefix(ev, window, cx),
                _ => {}
            }
            cx.notify();
            return true;
        }
        if bound != Some(Bound::Act(Prefix::PassThrough)) {
            return false;
        }
        let at = Instant::now();
        self.prefix.armed = Some(at);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PREFIX_TIMEOUT).await;
            this.update(cx, |this, cx| {
                if this.prefix.armed == Some(at) {
                    this.prefix.armed = None;
                    cx.notify();
                }
            })
        })
        .detach();
        cx.notify();
        true
    }

    /// The focused column takes the prefix here: a column, not a terminal's (nor the agent's
    /// own live pane), no sheet or keys panel over it.
    fn prefix_here(&self, window: &Window, cx: &Context<Self>) -> bool {
        let col = self.strip.focused();
        let panel = self.keys.is_some() && !self.column_focused(window, cx);
        let slot = self.sheets.iter().find(|s| s.id == col);
        let term = self.terms.iter().any(|(id, _)| *id == col)
            || (col == AGENT && slot.is_some_and(|s| s.sheet.header(cx).mode == "TERM"));
        self.overlay.is_none() && !panel && slot.is_some() && !term
    }

    fn column_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        let col = self.strip.focused();
        let slot = self.sheets.iter().find(|s| s.id == col);
        slot.is_some_and(|s| s.sheet.focus(cx).contains_focused(window, cx))
    }

    /// `C-f C-f`: the prefix key itself to the column (nvim's page down), past the prefix.
    fn pass_prefix(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.prefix.literal = true;
        let key = ev.keystroke.clone();
        let this = cx.entity().downgrade();
        window.defer(cx, move |window, cx| {
            window.dispatch_keystroke(key, cx);
            let _ = this.update(cx, |this, _| this.prefix.literal = false);
        });
    }
}
