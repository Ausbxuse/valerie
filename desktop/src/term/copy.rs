//! Keyboard copy mode (Alt-[, PageUp, C-f [), like tmux's copy-mode-vi: a vi cursor over the scrollback, v/V/C-v select, y yanks, / and ? search with n/N.

use alacritty_terminal::{
    Term,
    event::EventListener,
    grid::{Dimensions, Scroll},
    index::{Boundary, Column, Direction, Point, Side},
    selection::{Selection, SelectionType},
    term::{TermMode, search::RegexSearch},
};

use super::keymap::{Act, COMMANDS, CTRL, MOVES, NAMED};
use super::keys::Key;
use crate::keys::local::{find, starts};

/// What a key did.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay,
    Exit,
    /// Copy this and leave.
    Yank(String),
}

/// Copy mode on one terminal: the search being typed, the last search, a pending `g`.
#[derive(Default)]
pub struct Copy {
    /// A search being typed: (forward, text so far).
    prompt: Option<(bool, String)>,
    search: Option<(bool, String)>,
    pending_g: bool,
    not_found: bool,
}

impl Copy {
    /// Puts `term` in vi mode with the cursor where the shell's is.
    pub fn enter<T: EventListener>(term: &mut Term<T>, page_up: bool) -> Self {
        if !term.mode().contains(TermMode::VI) {
            term.toggle_vi_mode();
        }
        if page_up {
            term.scroll_display(Scroll::PageUp);
        }
        Copy::default()
    }

    /// Back to the live screen, no selection.
    pub fn leave<T: EventListener>(term: &mut Term<T>) {
        term.selection = None;
        if term.mode().contains(TermMode::VI) {
            term.toggle_vi_mode();
        }
        term.scroll_display(Scroll::Bottom);
    }

    /// What the column shows beside the COPY pill: the prompt, the search, the scroll.
    pub fn status<T>(&self, term: &Term<T>) -> String {
        if let Some((fwd, t)) = &self.prompt {
            return format!("{}{t}", if *fwd { '/' } else { '?' });
        }
        let mut s = String::new();
        if let Some((fwd, q)) = &self.search {
            s.push_str(&format!("{}{q}", if *fwd { '/' } else { '?' }));
            if self.not_found {
                s.push_str("  not found");
            }
            s.push_str("  ");
        }
        let g = term.grid();
        s.push_str(&format!("[{}/{}]", g.display_offset(), g.history_size()));
        s
    }

    pub fn key<T: EventListener>(&mut self, term: &mut Term<T>, k: &Key) -> Step {
        if self.prompt.is_some() {
            self.prompt_key(term, k);
            return Step::Stay;
        }
        let g = std::mem::take(&mut self.pending_g);
        let ch = k.text.as_deref().and_then(|t| t.chars().next());
        let act = if k.mods.ctrl {
            find(CTRL, &format!("ctrl+{}", k.key))
        } else if let Some(a) = find(NAMED, &k.key) {
            Some(a)
        } else if let Some(c) = ch {
            let c = c.to_string();
            let seq = g.then(|| find(COMMANDS, &format!("g{c}"))).flatten();
            let act = seq.or_else(|| find(MOVES, &c).or_else(|| find(COMMANDS, &c)));
            self.pending_g = act.is_none() && starts(COMMANDS, &c);
            act
        } else {
            None
        };
        act.map_or(Step::Stay, |a| self.act(term, a))
    }

    fn act<T: EventListener>(&mut self, term: &mut Term<T>, act: Act) -> Step {
        let half = (term.screen_lines() / 2).max(1) as i32;
        match act {
            Act::Escape if term.selection.is_some() => term.selection = None,
            Act::Leave | Act::Escape => return Step::Exit,
            Act::Enter if term.selection.is_some() => return yank(term),
            Act::Enter => {}
            Act::Half(dir) => term.scroll_display(Scroll::Delta(dir * half)),
            Act::Page(true) => term.scroll_display(Scroll::PageUp),
            Act::Page(false) => term.scroll_display(Scroll::PageDown),
            Act::Lines(n) => term.scroll_display(Scroll::Delta(n)),
            Act::Move(m) => term.vi_motion(m),
            Act::Select(ty) => select(term, ty),
            Act::Yank => return yank(term),
            Act::Top => term.vi_goto_point(Point::new(term.topmost_line(), Column(0))),
            Act::Bottom => term.vi_goto_point(Point::new(term.bottommost_line(), Column(0))),
            Act::Search(fwd) => self.prompt = Some((fwd, String::new())),
            Act::Next(same) => self.find(term, same),
        }
        Step::Stay
    }

    fn prompt_key<T: EventListener>(&mut self, term: &mut Term<T>, k: &Key) {
        let Some((fwd, text)) = self.prompt.as_mut() else {
            return;
        };
        match k.key.as_str() {
            "escape" => self.prompt = None,
            "backspace" if text.pop().is_none() => self.prompt = None,
            "backspace" => {}
            "enter" => {
                let fwd = *fwd;
                let text = std::mem::take(text);
                self.prompt = None;
                if !text.is_empty() {
                    self.search = Some((fwd, text));
                }
                self.find(term, true);
            }
            _ if k.mods.ctrl || k.mods.alt => {}
            _ => text.extend(
                k.text
                    .iter()
                    .flat_map(|t| t.chars())
                    .filter(|c| !c.is_control()),
            ),
        }
    }

    /// The next match of the last search (`same`: in its direction; else the other way).
    fn find<T: EventListener>(&mut self, term: &mut Term<T>, same: bool) {
        let Some((fwd, pattern)) = self.search.clone() else {
            return;
        };
        let Ok(mut re) = RegexSearch::new(&pattern) else {
            self.not_found = true;
            return;
        };
        let cur = term.vi_mode_cursor.point;
        let (origin, dir) = if fwd == same {
            (cur.add(term, Boundary::None, 1), Direction::Right)
        } else {
            (cur.sub(term, Boundary::None, 1), Direction::Left)
        };
        let found = term.search_next(&mut re, origin, dir, Side::Left, None);
        self.not_found = found.is_none();
        if let Some(m) = found {
            term.vi_goto_point(*m.start());
        }
    }
}

/// v/V/C-v: starts a selection of that kind at the cursor, or ends one of the same kind.
fn select<T: EventListener>(term: &mut Term<T>, ty: SelectionType) {
    if term.selection.as_ref().is_some_and(|s| s.ty == ty) {
        term.selection = None;
        return;
    }
    let mut sel = Selection::new(ty, term.vi_mode_cursor.point, Side::Left);
    sel.include_all();
    term.selection = Some(sel);
}

/// The selection, or with none the cursor's line (tmux's `yy`), without trailing blanks.
fn yank<T: EventListener>(term: &mut Term<T>) -> Step {
    let text = match term.selection_to_string() {
        Some(t) => t,
        None => {
            let line = term.vi_mode_cursor.point.line;
            let last = Column(term.columns().saturating_sub(1));
            term.bounds_to_string(Point::new(line, Column(0)), Point::new(line, last))
        }
    };
    let text: Vec<&str> = text.lines().map(str::trim_end).collect();
    Step::Yank(text.join("\n"))
}

#[cfg(test)]
#[path = "copy_tests.rs"]
mod tests;
