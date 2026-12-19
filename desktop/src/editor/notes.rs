//! What the editor knows beyond the grid (no gpui): nvim's listed buffers (the tabs), the lines of each Markdown buffer it follows (`nvim_buf_attach`), the cursor's line in it, and whether a note shows rich (rendered) or raw (the grid).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use rmpv::Value;

use super::caret::At;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Buffer {
    pub nr: i64,
    pub path: String,
    pub modified: bool,
}

#[derive(Debug, Default)]
pub struct Notes {
    pub buffers: Vec<Buffer>,
    pub current: i64,
    /// Lines of the Markdown buffers being followed.
    lines: HashMap<i64, Vec<String>>,
    /// Each one's text's number, and the last one given: every change has its own.
    texts: HashMap<i64, u64>,
    given: u64,
    /// The words of a text, by its number.
    counted: Cell<(u64, u64)>,
    /// Notes the user switched to raw (`:ValerieRaw`).
    raw: HashSet<i64>,
    /// The cursor's line and the line count of the current note (1-based).
    pub line: (usize, usize),
    /// The cursor's byte column (1-based).
    pub col: usize,
    /// The cursor's screen column (1-based, `virtcol`) and the buffer's filetype, for the header.
    pub vcol: usize,
    pub filetype: String,
    /// The words just yanked while they are lit: first and last character (line, byte column
    /// from 0), whole lines or not.
    pub yanked: Option<(At, At, bool)>,
    /// `mode()` and where its visual selection started (line, byte column from 0).
    pub mode: String,
    from: (usize, usize),
    /// The note being opened, as read from disk, shown until nvim's copy of it arrives.
    seed: Option<(String, Vec<String>)>,
    /// The current window's decorations (decor.lua): the code view's gutter.
    pub decor: super::decor::Decor,
    /// The tab page's split windows (`valerie_wins`): each one's top-left cell and buffer.
    wins: Vec<(i64, i64, i64)>,
}

/// What the editor must ask nvim for.
#[derive(Debug, PartialEq, Eq)]
pub enum Ask {
    /// Follow this buffer's lines (`nvim_buf_attach` with its whole text first).
    Attach(i64),
}

pub fn is_markdown(path: &str) -> bool {
    let lower = path.to_ascii_lowercase();
    lower.ends_with(".md") || lower.ends_with(".markdown")
}

impl Notes {
    /// Takes a notification; the shim's `valerie_*` ones and buffer line events.
    pub fn notify(&mut self, method: &str, a: &[Value]) -> Option<Ask> {
        match method {
            "valerie_bufs" => return self.buffers(a),
            "valerie_wins" => return self.windows(a),
            "nvim_buf_lines_event" => self.lines_event(a),
            // a reload from disk (autoreload.lua) detaches us: follow it again; the old lines
            // stay on screen until the whole new text arrives
            "nvim_buf_detach_event" => {
                let buf = a.first().and_then(handle)?;
                return self.lines.contains_key(&buf).then_some(Ask::Attach(buf));
            }
            "valerie_view" => match a.first().and_then(Value::as_str) {
                Some("raw") => _ = self.raw.insert(self.current),
                Some("rich") => _ = self.raw.remove(&self.current),
                _ => {}
            },
            "valerie_yank" => {
                let at = |l, c| (int(a, l) as usize, int(a, c).max(0) as usize);
                let whole = a.get(4).and_then(Value::as_bool).unwrap_or(false);
                self.yanked = Some((at(0, 1), at(2, 3), whole));
            }
            "valerie_editor" => self.decor = super::decor::Decor::parse(a).unwrap_or_default(),
            "valerie_line" => {
                self.line = (int(a, 0) as usize, int(a, 1) as usize);
                self.col = int(a, 2).max(1) as usize;
                self.vcol = int(a, 3).max(1) as usize;
                self.filetype = a.get(4).and_then(Value::as_str).unwrap_or("").to_owned();
                self.mode = a.get(5).and_then(Value::as_str).unwrap_or("").to_owned();
                self.from = (int(a, 6) as usize, (int(a, 7) - 1).max(0) as usize);
            }
            _ => {}
        }
        None
    }

    /// A note opened at start: its text from disk (empty when it can't be read here) draws
    /// rich from the first frame, before nvim has answered.
    pub fn seed(&mut self, path: &str, text: Option<String>) {
        if is_markdown(path) {
            let lines = text.map_or_else(Vec::new, |t| t.lines().map(String::from).collect());
            self.seed = Some((path.to_owned(), lines));
        }
    }

    /// The note's lines when it shows rich: a Markdown buffer, not switched to raw, in every
    /// mode but a block selection (columns are the grid's).
    pub fn rich(&self) -> Option<&[String]> {
        if let Some((_, seed)) = &self.seed {
            return Some(seed.as_slice());
        }
        if self.mode == "\u{16}" || self.raw.contains(&self.current) {
            return None;
        }
        self.lines.get(&self.current).map(Vec::as_slice)
    }

    /// The number of the text `rich` gives.
    pub fn text(&self) -> u64 {
        match &self.seed {
            Some(_) => 0,
            None => self.text_of(self.current),
        }
    }

    fn text_of(&self, buf: i64) -> u64 {
        self.texts.get(&buf).copied().unwrap_or_default()
    }

    /// The visual selection's other end (its line, its byte column from 0) and whether it takes
    /// whole lines, while there is one.
    pub fn visual(&self) -> Option<((usize, usize), bool)> {
        let whole = match self.mode.as_str() {
            "v" => false,
            "V" => true,
            _ => return None,
        };
        Some((self.from, whole))
    }

    /// The current note's words, once nvim's copy of it has arrived.
    pub fn words(&self) -> Option<u64> {
        let lines = self.lines.get(&self.current)?;
        let text = self.text_of(self.current);
        if self.counted.get().0 != text {
            self.counted.set((text, words(lines)));
        }
        Some(self.counted.get().1)
    }

    /// The current buffer's file.
    pub fn path(&self) -> Option<&str> {
        let buf = self.buffers.iter().find(|b| b.nr == self.current)?;
        (!buf.path.is_empty()).then_some(buf.path.as_str())
    }

    fn buffers(&mut self, a: &[Value]) -> Option<Ask> {
        self.current = int(a, 0);
        let list = a.get(1).and_then(Value::as_array).map_or(&[][..], |v| v);
        self.buffers = list
            .iter()
            .filter_map(Value::as_array)
            .map(|b| Buffer {
                nr: int(b, 0),
                path: b.get(1).and_then(Value::as_str).unwrap_or_default().into(),
                modified: b.get(2).and_then(Value::as_bool).unwrap_or(false),
            })
            .collect();
        self.lines
            .retain(|nr, _| self.buffers.iter().any(|b| b.nr == *nr));
        let cur = self.buffers.iter().find(|b| b.nr == self.current)?;
        if self.seed.as_ref().is_some_and(|(p, _)| *p != cur.path) {
            self.seed = None;
        }
        if !is_markdown(&cur.path) || self.lines.contains_key(&cur.nr) {
            return None;
        }
        self.lines.insert(cur.nr, Vec::new());
        Some(Ask::Attach(cur.nr))
    }

    /// `[[row, col, buf], …]`: the split windows; a note shown in one is followed too.
    fn windows(&mut self, a: &[Value]) -> Option<Ask> {
        let list = a.first().and_then(Value::as_array).map_or(&[][..], |v| v);
        self.wins = list
            .iter()
            .filter_map(Value::as_array)
            .map(|w| (int(w, 0), int(w, 1), w.get(2).and_then(handle).unwrap_or(0)))
            .collect();
        let path = |nr: i64| self.buffers.iter().find(|b| b.nr == nr).map(|b| &b.path);
        let new =
            self.wins.iter().map(|w| w.2).find(|nr| {
                !self.lines.contains_key(nr) && path(*nr).is_some_and(|p| is_markdown(p))
            })?;
        self.lines.insert(new, Vec::new());
        Some(Ask::Attach(new))
    }

    /// The note a split window at (`row`, `col`) shows rich: its file, its text's number and
    /// lines (a window on
    /// another buffer, or a note switched to raw, shows the grid).
    pub fn in_split(&self, row: i64, col: i64) -> Option<(&str, u64, &[String])> {
        let (_, _, nr) = self.wins.iter().find(|w| (w.0, w.1) == (row, col))?;
        let buf = self.buffers.iter().find(|b| b.nr == *nr)?;
        let lines = self.lines.get(nr).filter(|l| !l.is_empty())?;
        (!self.raw.contains(nr)).then_some((buf.path.as_str(), self.text_of(*nr), lines.as_slice()))
    }

    /// `[buf, changedtick, first, last, lines, more]`: lines `first..last` replaced (`last` -1:
    /// to the end, the whole text on attach).
    fn lines_event(&mut self, a: &[Value]) {
        let buf = a.first().and_then(handle);
        if buf == Some(self.current) {
            self.seed = None;
        }
        let Some(lines) = buf.and_then(|b| self.lines.get_mut(&b)) else {
            return;
        };
        self.given += 1;
        self.texts.insert(buf.unwrap_or_default(), self.given);
        let new = a.get(4).and_then(Value::as_array).map_or(&[][..], |v| v);
        let new = new
            .iter()
            .map(|l| l.as_str().unwrap_or_default().to_owned());
        let first = (int(a, 2).max(0) as usize).min(lines.len());
        let last = match int(a, 3) {
            -1 => lines.len(),
            n => (n.max(0) as usize).clamp(first, lines.len()),
        };
        lines.splice(first..last, new);
    }
}

/// The words of `lines`.
pub fn words(lines: &[String]) -> u64 {
    let of = |l: &String| l.split_whitespace().count() as u64;
    lines.iter().map(of).sum()
}

fn int(a: &[Value], k: usize) -> i64 {
    a.get(k).and_then(Value::as_i64).unwrap_or(0)
}

/// A buffer handle: an msgpack EXT holding an integer, or a plain integer.
fn handle(v: &Value) -> Option<i64> {
    match v {
        Value::Ext(_, data) => rmpv::decode::read_value(&mut &data[..]).ok()?.as_i64(),
        other => other.as_i64(),
    }
}

#[cfg(test)]
#[path = "notes_tests.rs"]
mod tests;
