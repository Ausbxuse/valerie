//! Visual mode, `yy` and `f` hints carried out on `AgentsView`: the keys, the copy, the note
//! under the thread, the hint chips, and opening a hinted file (the shell's open-file path) or
//! URL (the browser column).

use std::path::PathBuf;

use gpui::{
    ClipboardItem, Context, Div, EventEmitter, FontWeight, SharedString, Window, div, prelude::*,
    px,
};

use super::hints;
use super::view::AgentsView;
use super::visual::{self, Outcome, Visual};
use crate::files::view::OpenFile;
use crate::fonts;
use crate::term::hints::{Hints, Step, Target};
use crate::theme::Theme;
use crate::theme::size::{self, cp};

impl EventEmitter<OpenFile> for AgentsView {}

/// What visual mode, a pending `y` and the hints hold between keys.
#[derive(Default)]
pub struct Select {
    pub(super) visual: Option<Visual>,
    pub(super) mouse: super::mouse_sel_view::Mouse,
    hints: Option<Hints>,
    /// The first `y` of `yy`.
    y: bool,
    note: Option<String>,
    /// The reply `yy` took and a count that restarts its flash.
    pub(super) yanked: Option<(String, u64)>,
}

impl AgentsView {
    /// A key for visual mode, `yy` or the hints; false: not theirs.
    pub(super) fn select_key(
        &mut self,
        key: &str,
        ctrl: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.sel_key(key, ctrl, cx) {
            return true;
        }
        let s = &mut self.select;
        let was_y = std::mem::take(&mut s.y);
        let had_note = s.note.take().is_some();
        let done = if s.hints.is_some() {
            self.hint_key(key, window, cx)
        } else if s.visual.is_some() {
            self.visual_key(if ctrl && key == "c" { "y" } else { key }, cx)
        } else if ctrl {
            false
        } else {
            match key {
                "y" if was_y => self.yank_reply(cx),
                "y" => self.select.y = true,
                "v" | "V" => self.visual_start(key == "V"),
                "f" => self.hints_start(),
                _ => {}
            }
            matches!(key, "y" | "v" | "V" | "f")
        };
        if done || had_note {
            self.redraw_rows();
            cx.notify();
        }
        done
    }

    /// Another agent opens: no step stays open and no note follows it (iter-864's are per agent).
    pub(super) fn left_agent(&mut self) {
        self.opened.clear();
        self.select.note = None;
    }

    /// A note over the thread's foot until the next key.
    pub(super) fn say(&mut self, note: &str) {
        self.select.note = Some(note.into());
        self.redraw_rows();
    }

    /// `yy`: the draft's line at the caret, else the last reply.
    fn yank_reply(&mut self, cx: &mut Context<Self>) {
        let draft = &self.composer.read(cx).composer;
        let text = match draft.is_empty() {
            false => Some(draft.line().to_owned()).filter(|l| !l.trim().is_empty()),
            true => visual::last_reply(&self.rows).map(str::to_owned),
        };
        if draft.is_empty() && text.is_some() {
            let key = self.rows.iter().rev().find(|r| visual::is_reply(r));
            let n = self.select.yanked.as_ref().map_or(0, |y| y.1) + 1;
            self.select.yanked = key.map(|r| (r.key.clone(), n));
        }
        self.select.note = Some(match text {
            Some(text) => self.copy_text(text, cx),
            None => "Nothing to yank".into(),
        });
    }

    pub(super) fn copy_text(&self, text: String, cx: &mut Context<Self>) -> String {
        let note = visual::note(&text);
        crate::clip::write(ClipboardItem::new_string(text), cx);
        note
    }

    /// The first line of the row at the thread's top.
    fn visual_start(&mut self, linewise: bool) {
        let lines = visual::lines(&self.rows);
        let top = self.first_shown();
        let at = lines
            .iter()
            .position(|l| l.row >= top)
            .unwrap_or(lines.len());
        self.select.visual = Visual::new(lines.len(), at, linewise);
        self.select.mouse.paint.sel = None;
        self.select.note = Some(match self.select.visual {
            Some(_) => mode_note(linewise).into(),
            None => "No text to select".into(),
        });
    }

    fn visual_key(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let Some(mut v) = self.select.visual else {
            return false;
        };
        let lines = visual::lines(&self.rows);
        match v.key(key, lines.len()) {
            Outcome::Ignored => return false,
            Outcome::Leave => self.select.visual = None,
            Outcome::Yank => {
                self.select.visual = None;
                self.select.note = Some(self.copy_text(v.text(&lines), cx));
            }
            Outcome::Moved => {
                self.select.visual = Some(v);
                self.select.note = Some(mode_note(v.linewise).into());
                if let Some(l) = lines.get(v.cursor) {
                    self.reveal_row(l.row);
                }
            }
        }
        true
    }

    /// Labels the paths and URLs the rows on screen name.
    fn hints_start(&mut self) {
        let shown: Vec<usize> = self.shown_rows().collect();
        let (top, end) = (shown.first(), shown.last().map(|l| l + 1));
        let rows = self.rows.get(*top.unwrap_or(&0)..end.unwrap_or(0));
        let lines = hints::lines(rows.unwrap_or_default());
        let cwd = self
            .state
            .agent()
            .map(|a| a.cwd.clone())
            .unwrap_or_default();
        let hints = hints::build(lines.iter().map(String::as_str), &PathBuf::from(cwd));
        if hints.items.is_empty() {
            self.select.note = Some("No paths on screen".into());
        } else {
            self.select.hints = Some(hints);
        }
    }

    fn hint_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(hints) = self.select.hints.as_mut() else {
            return false;
        };
        let step = match key {
            "backspace" => hints.key(None),
            k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphabetic() => {
                hints.key(k.chars().next())
            }
            _ => Step::Exit,
        };
        match step {
            Step::Stay => {}
            Step::Exit => self.select.hints = None,
            Step::Open(target) => {
                self.select.hints = None;
                match target {
                    Target::Path(path, line) => cx.emit(OpenFile(path, line)),
                    Target::Url(url) => crate::browser::links::open(&url, window, cx),
                }
            }
        }
        true
    }

    /// The first row painted inside the thread's viewport (the list's logical top sits at the
    /// end while it follows the bottom).
    pub(super) fn first_shown(&self) -> usize {
        self.shown_rows().next().unwrap_or(0)
    }

    /// The rows painted between the thread's top and its composer.
    fn shown_rows(&self) -> impl Iterator<Item = usize> {
        let view = self.list.viewport_bounds();
        let foot = view.bottom() - px(self.composer_h.get());
        let on = move |ix: &usize| {
            let b = self.list.bounds_for_item(*ix);
            b.is_some_and(|b| b.bottom() > view.top() && b.top() < foot)
        };
        (0..self.rows.len()).filter(on)
    }

    /// Whether row `ix` is in the visual selection.
    pub(super) fn selected(&self, ix: usize) -> bool {
        let Some(v) = &self.select.visual else {
            return false;
        };
        v.covers(&visual::lines(&self.rows), ix)
    }

    /// The selection's wash, painted on or off: rows measure again.
    fn redraw_rows(&mut self) {
        self.list.remeasure();
    }

    /// The note and the hint chips, over the thread's foot above the composer.
    pub(super) fn select_el(&self, theme: &Theme) -> Option<Div> {
        let note = self.select.note.clone();
        let hints = self.select.hints.as_ref();
        if hints.is_none() {
            return note.map(|n| self.note_el(n, theme));
        }
        let chips = hints.into_iter().flat_map(hints::shown).map(|h| {
            let label = SharedString::from(h.label.clone());
            div()
                .flex()
                .gap(px(6.))
                .child(
                    div()
                        .px(px(4.))
                        .rounded(px(3.))
                        .bg(theme.accent)
                        .text_color(theme.send_fg)
                        .font_weight(FontWeight::BOLD)
                        .child(label),
                )
                .child(div().text_color(theme.text_2).child(hints::name(&h.target)))
        });
        let at = self.composer_h.get() + 8.;
        let el = div()
            .absolute()
            .left(px(16.))
            .bottom(px(at))
            .max_h(px(320.));
        let box_ = el.flex().flex_col().gap(px(4.)).p(px(8.)).rounded(px(8.));
        let box_ = box_.bg(theme.bg_2).border_1().border_color(theme.line);
        let box_ = box_
            .font_family(fonts::MONO)
            .text_size(px(12.))
            .overflow_hidden();
        Some(
            box_.children(chips)
                .children(note.map(|n| div().text_color(theme.text_2).child(n))),
        )
    }
}

impl AgentsView {
    /// A note alone (copied, refused, a hint), as iter-864's: small and quiet, right-aligned
    /// in the reading column just over the composer's card, on a chip of the ground.
    fn note_el(&self, note: String, theme: &Theme) -> Div {
        let chip = div()
            .px(px(cp(4.0)))
            .rounded(px(size::CHIP_RADIUS()))
            .bg(theme.bg)
            .font_family(fonts::SANS)
            .text_size(px(cp(12.0)))
            .line_height(px(cp(16.0)))
            .text_color(theme.text_3)
            .child(note);
        let row = div().flex().justify_end().px(px(cp(18.0))).child(chip);
        let rise = self.composer_h.get() + cp(14.0) - cp(16.0);
        div()
            .absolute()
            .left_0()
            .right_0()
            .bottom(px(rise))
            .child(super::thread::column(row))
    }
}

fn mode_note(linewise: bool) -> &'static str {
    match linewise {
        true => "-- VISUAL LINE --",
        false => "-- VISUAL --",
    }
}
