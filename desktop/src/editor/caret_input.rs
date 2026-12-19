//! The rich note's caret input (iter-864's md/input.rs): a press puts nvim's cursor on the text under it; `gj`/`gk` move it one drawn line and `gx` follows the link under it (as a click does), the `g` held back until the key after it.

use std::time::Duration;

use gpui::{
    App, Context, Div, KeyDownEvent, MouseButton, MouseDownEvent, Pixels, Point, Task, Window,
    prelude::*,
};
use rmpv::Value;

use super::caret::{self, At};
use super::live::{Kept, Live};
use super::live_el::{Caret, Seen};
use super::note_rows::Heights;
use super::redraw::Shape;
use super::view::EditorView;
use super::waves::waves;
use crate::agents::copy::Copied;
use crate::agents::prose_text::Sel;

/// How long a yank stays lit (`on_yank`'s time).
const YANK_FLASH: Duration = Duration::from_millis(150);

/// Where the rich note's texts were painted, and a `g` waiting for its second key.
#[derive(Default)]
pub struct RichCaret {
    pub sel: Sel,
    pub seen: Seen,
    pub(super) read: Kept,
    /// The heights of the note's rows.
    pub heights: Heights,
    /// Which code card's copy button just copied.
    pub copied: Copied,
    /// The end of the yank's flash.
    flash: Option<Task<()>>,
    g: bool,
    /// The last move sent, and where nvim's cursor was when it was sent: until nvim tells
    /// the new place, a key held down moves on from the sent one.
    sent: Option<(At, At)>,
}

/// The rich note's page: a press moves nvim's cursor there.
pub fn press(page: Div, cx: &mut Context<EditorView>) -> Div {
    page.on_mouse_down(
        MouseButton::Left,
        cx.listener(|v, ev: &MouseDownEvent, window, cx| {
            window.focus(&v.focus, cx);
            v.rich_press(ev.position);
        }),
    )
}

impl EditorView {
    /// The note's lines and the note as drawn, while it shows rich.
    pub(super) fn rich_note(&self) -> Option<(&[String], Live)> {
        let lines = self.notes.rich()?;
        let read = self
            .caret
            .read
            .read(self.notes.text(), lines, self.notes.path());
        let here = (self.notes.line.0, self.notes.col.saturating_sub(1));
        let typing = matches!(self.screen.mode_word(), "INSR" | "RPLC");
        let from = self.notes.visual();
        let mut live = Live::of(&read, lines, Some(here), typing, from);
        if let (None, Some((start, end, whole))) = (from, self.notes.yanked) {
            live.picked = live.selection(lines, end, (start, whole));
        }
        Some((lines, live))
    }

    /// Shows the words just yanked for a moment, as nvim's `vim.hl.on_yank` does.
    pub(super) fn flash_yank(&mut self, cx: &mut Context<Self>) {
        self.caret.flash = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(YANK_FLASH).await;
            let _ = this.update(cx, |v, cx| {
                v.notes.yanked = None;
                cx.notify();
            });
        }));
    }

    /// The caret to draw on `live`.
    pub(super) fn rich_caret(&self, live: &Live, focused: bool) -> Option<Caret> {
        Some(Caret {
            spot: live.caret.clone()?,
            hung: live.hung.clone(),
            at: (self.notes.line.0, self.notes.col),
            shape: match self.screen.ext.cmdline {
                Some(_) => Shape::Block,
                None => self.screen.shape(),
            },
            focused: focused && self.screen.ext.cmdline.is_none(),
            snap: self.motion.holding() || !self.preedit.is_empty(),
            preedit: self.preedit.clone(),
            waves: self.notes.rich().map_or_else(Vec::new, |lines| {
                waves(lines, &live.read, &self.notes.decor.diags)
            }),
        })
    }

    fn rich_press(&mut self, p: Point<Pixels>) {
        let Some((lines, live)) = self.rich_note() else {
            return;
        };
        let at = caret::under(&self.caret.sel, p)
            .and_then(|(b, off)| caret::place(lines, &live.read, b, off));
        if let Some(at) = at {
            self.set_cursor(at);
        }
    }

    /// nvim's cursor to `at` (line 1-based, byte column 0-based).
    fn set_cursor(&self, (line, col): At) {
        if let Some(s) = &self.session {
            let pos = Value::Array(vec![line.into(), col.into()]);
            s.nvim.call("nvim_win_set_cursor", vec![0.into(), pos]);
        }
    }

    /// A plain key on the rich note: true when it was taken here.
    pub(super) fn rich_key(
        &mut self,
        ev: &KeyDownEvent,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        // only a command's `g` is held: typing, selecting and the command line go to nvim
        if self.screen.mode_word() != "NORM" {
            self.caret.g = false;
            return false;
        }
        let m = ev.keystroke.modifiers;
        let key = match m.control || m.alt || m.platform || m.shift {
            true => "",
            false => ev.keystroke.key.as_str(),
        };
        if !std::mem::take(&mut self.caret.g) {
            self.caret.g = key == "g" && self.notes.rich().is_some();
            return self.caret.g;
        }
        let done = match key {
            "j" | "k" => self.rich_step(key == "j"),
            "x" => self.rich_follow(window, cx),
            _ => false,
        };
        match (done, key) {
            (true, _) => {}
            (false, "j" | "k" | "x") => self.send(&format!("g{key}")),
            (false, _) => {
                self.send("g");
                return false;
            }
        }
        true
    }

    /// The caret one drawn line down or up; false when it isn't on drawn text.
    fn rich_step(&mut self, down: bool) -> bool {
        let Some((lines, live)) = self.rich_note() else {
            return false;
        };
        let told = (self.notes.line.0, self.notes.col.saturating_sub(1));
        let here = match self.caret.sent {
            Some((to, from)) if from == told => to,
            _ => told,
        };
        let to = caret::drawn(lines, &live.read, here)
            .and_then(|(b, off)| caret::line_step(&self.caret.sel, b, off, down))
            .and_then(|(b, off)| caret::place(lines, &live.read, b, off));
        let Some(to) = to else {
            return false;
        };
        self.caret.sent = Some((to, told));
        self.set_cursor(to);
        true
    }

    /// Opens the link under the caret, as a click on it does; false when there is none.
    fn rich_follow(&self, window: &mut Window, cx: &mut App) -> bool {
        let Some((lines, live)) = self.rich_note() else {
            return false;
        };
        let here = (self.notes.line.0, self.notes.col.saturating_sub(1));
        let url = caret::drawn(lines, &live.read, here)
            .and_then(|(b, off)| caret::link_at(&live.read.blocks, b, off));
        url.map(|u| crate::browser::links::open(&u, window, cx))
            .is_some()
    }
}
