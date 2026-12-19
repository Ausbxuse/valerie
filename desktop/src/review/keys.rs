//! The review column's keys (its key table) and the cursor they move: j/k a row, ]c/[c a hunk,
//! gg/G the ends, Enter opens the row's file at its line, x/X revert a hunk or the whole turn once
//! y confirms, ga sends a hunk to the agent, q/Esc closes. A state machine without gpui.

use std::collections::HashMap;

use super::model::{File, Row, first_change, new_before, rows};
use crate::keys::local::{Group, Key, find, group, k, starts};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Move(i32),
    Hunk(i32),
    Top,
    Bottom,
    /// Down (1) or up (-1) half a screen, or a screen less two rows.
    Half(i32),
    Page(i32),
    Open,
    Send,
    Revert,
    RevertAll,
    Close,
}

const KEYS: &[Key<Act>] = &[
    k(&["j", "down"], Act::Move(1), "Next row"),
    k(&["k", "up"], Act::Move(-1), "Previous row"),
    k(&["]c"], Act::Hunk(1), "Next hunk"),
    k(&["[c"], Act::Hunk(-1), "Previous hunk"),
    k(&["gg", "home"], Act::Top, "First row"),
    k(&["G", "end"], Act::Bottom, "Last row"),
    k(&["ctrl+d"], Act::Half(1), "Half a page down"),
    k(&["ctrl+u"], Act::Half(-1), "Half a page up"),
    k(&["ctrl+f", "pagedown"], Act::Page(1), "A page down"),
    k(&["ctrl+b", "pageup"], Act::Page(-1), "A page up"),
    k(&["enter"], Act::Open, "Open the file at the line"),
    k(&["ga"], Act::Send, "Send the hunk to the agent"),
    k(&["x"], Act::Revert, "Revert the hunk (y confirms)"),
    k(&["X"], Act::RevertAll, "Revert the whole turn (y confirms)"),
    k(&["q", "escape"], Act::Close, "Close the review"),
];

/// The keys panel's group for the review column.
pub fn groups() -> Vec<Group> {
    vec![group("Review", KEYS)]
}

/// What a key asks of the view.
#[derive(Debug, PartialEq)]
pub enum Out {
    Draw,
    /// A hunk's file, and the row's line counted from the hunk's first change.
    Open((usize, usize), i64),
    /// This hunk to the agent's composer.
    Send(usize, usize),
    /// Confirmed: these hunks to revert, in this order.
    Revert(Vec<(usize, usize)>),
    Close,
    Ignored,
}

/// What `x` or `X` waits for y on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ask {
    Hunk(usize, usize),
    Turn,
}

/// The files, their rows and the cursor.
pub struct Review {
    pub files: Vec<File>,
    pub rows: Vec<Row>,
    pub at: usize,
    /// Rows on screen.
    pub fit: usize,
    /// The line each hunk's new text starts on in its file (none: not found, its first is 1).
    pub starts: HashMap<(usize, usize), u32>,
    prefix: Option<String>,
    pub ask: Option<Ask>,
    pub reverted: Vec<(usize, usize)>,
    pub note: Option<String>,
}

impl Review {
    pub fn new(files: Vec<File>) -> Self {
        let rows = rows(&files);
        Review {
            files,
            at: (rows.iter())
                .position(|r| matches!(r, Row::Hunk(..)))
                .unwrap_or(0),
            rows,
            fit: 1,
            starts: HashMap::new(),
            prefix: None,
            ask: None,
            reverted: Vec::new(),
            note: None,
        }
    }

    /// The line hunk `(f, h)`'s new text starts on.
    pub fn start(&self, fh: (usize, usize)) -> u32 {
        self.starts.get(&fh).copied().unwrap_or(1)
    }

    /// The row's line, counted from its hunk's first change.
    fn line(&self, (f, h): (usize, usize)) -> i64 {
        let hunk = &self.files[f].hunks[h];
        match self.rows[self.at] {
            Row::Line(_, _, l) => {
                let first = new_before(hunk, first_change(hunk));
                i64::from(new_before(hunk, l)) - i64::from(first)
            }
            _ => 0,
        }
    }

    /// The hunk of the row under the cursor (a file's line: its first).
    pub fn hunk(&self) -> Option<(usize, usize)> {
        match *self.rows.get(self.at)? {
            Row::Hunk(f, h) | Row::Line(f, h, _) => Some((f, h)),
            Row::Gap => None,
            Row::File(f) => (!self.files[f].hunks.is_empty()).then_some((f, 0)),
        }
    }

    /// `key` is a named key ("enter", "down") or the typed character.
    pub fn key(&mut self, key: &str) -> Out {
        if let Some(ask) = self.ask.take() {
            return self.answer(ask, key);
        }
        self.note = None;
        let key = match self.prefix.take() {
            Some(p) => format!("{p}{key}"),
            None if starts(KEYS, key) && find(KEYS, key).is_none() => {
                self.prefix = Some(key.into());
                return Out::Draw;
            }
            None => key.into(),
        };
        let Some(act) = find(KEYS, &key) else {
            return Out::Ignored;
        };
        let last = self.rows.len().saturating_sub(1);
        match act {
            Act::Move(by) => self.walk(by as isize),
            Act::Half(by) => self.walk(by as isize * (self.fit / 2) as isize),
            Act::Page(by) => self.walk(by as isize * self.fit.saturating_sub(2) as isize),
            Act::Hunk(by) if !self.jump(by) => {
                let end = if by > 0 { "last hunk" } else { "first hunk" };
                self.note = Some(end.into());
            }
            Act::Hunk(_) => {}
            Act::Top => self.at = 0,
            Act::Bottom => self.at = last,
            Act::Open => {
                let hunk = self.hunk();
                return hunk.map_or(Out::Ignored, |fh| Out::Open(fh, self.line(fh)));
            }
            Act::Send => {
                let hunk = self.hunk();
                return hunk.map_or(Out::Ignored, |(f, h)| Out::Send(f, h));
            }
            Act::Revert => match self.hunk() {
                Some(fh) if self.reverted.contains(&fh) => {
                    self.note = Some("already reverted".into())
                }
                fh => self.ask = fh.map(|(f, h)| Ask::Hunk(f, h)),
            },
            Act::RevertAll if self.pending().is_empty() => {
                self.note = Some("the whole turn is reverted already".into());
            }
            Act::RevertAll => self.ask = Some(Ask::Turn),
            Act::Close => return Out::Close,
        }
        Out::Draw
    }

    /// y reverts what was asked; any other key keeps it.
    fn answer(&mut self, ask: Ask, key: &str) -> Out {
        if key != "y" {
            self.note = Some("kept".into());
            return Out::Draw;
        }
        match ask {
            Ask::Hunk(f, h) => Out::Revert(vec![(f, h)]),
            Ask::Turn => Out::Revert(self.pending()),
        }
    }

    /// The hunks still to revert, last first, so each revert leaves the ones before it in place.
    pub fn pending(&self) -> Vec<(usize, usize)> {
        let all = self.files.iter().enumerate().rev();
        let each = all.flat_map(|(f, file)| (0..file.hunks.len()).rev().map(move |h| (f, h)));
        each.filter(|fh| !self.reverted.contains(fh)).collect()
    }

    /// What `x` or `X` asks, as the old app's bottom bar put it.
    pub fn question(&self) -> Option<String> {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        match self.ask? {
            Ask::Hunk(f, _) => {
                let name = self.files[f].path.rsplit('/').next().unwrap_or_default();
                Some(format!("revert this hunk of {name}? y/n"))
            }
            Ask::Turn => {
                let p = self.pending();
                let mut files: Vec<usize> = p.iter().map(|(f, _)| *f).collect();
                files.dedup();
                let (h, f) = (p.len(), files.len());
                Some(format!(
                    "revert the whole turn ({h} hunk{} in {f} file{})? y/n",
                    s(h),
                    s(f)
                ))
            }
        }
    }

    /// Each hunk's revert result: the ones that went back are marked, the note says how it went.
    pub fn reverted(&mut self, results: Vec<((usize, usize), Result<(), String>)>) {
        let s = |n: usize| if n == 1 { "" } else { "s" };
        let n = results.len();
        let mut failed: Vec<(usize, String)> = Vec::new();
        let mut ok = 0;
        for (fh, r) in results {
            match r {
                Ok(()) => {
                    ok += 1;
                    self.reverted.push(fh);
                }
                Err(e) if !failed.iter().any(|(f, _)| *f == fh.0) => failed.push((fh.0, e)),
                Err(_) => {}
            }
        }
        self.note = Some(match (n, failed.first()) {
            (1, None) => "hunk reverted".into(),
            (1, Some((_, e))) => format!("not reverted: {e}"),
            (_, None) => format!("turn reverted: {n} hunk{}", s(n)),
            _ => {
                let name = |f: usize| self.files[f].path.rsplit('/').next().unwrap_or_default();
                let why: Vec<String> = failed
                    .iter()
                    .map(|(f, e)| format!("{}: {e}", name(*f)))
                    .collect();
                format!(
                    "reverted {ok} of {n} hunk{}; not reverted: {}",
                    s(n),
                    why.join("; ")
                )
            }
        });
    }

    fn walk(&mut self, by: isize) {
        let last = self.rows.len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
    }

    /// To the next (or previous) hunk's header; false when there is none.
    fn jump(&mut self, by: i32) -> bool {
        let is_hunk = |i: &usize| matches!(self.rows[*i], Row::Hunk(..));
        let found = if by > 0 {
            (self.at + 1..self.rows.len()).find(is_hunk)
        } else {
            (0..self.at).rev().find(is_hunk)
        };
        if let Some(i) = found {
            self.at = i;
        }
        found.is_some()
    }
}

#[cfg(test)]
#[path = "keys_tests.rs"]
mod tests;
