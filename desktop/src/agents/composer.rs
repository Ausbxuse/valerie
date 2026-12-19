//! The composer's draft: its text, caret and IME preedit, edited key by key (no gpui).

use crate::keys::local::{self, k};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key<'a> {
    /// Typed or committed text (keyboard or input method).
    Char(&'a str),
    /// The clipboard's text; line endings become `\n`.
    Paste(&'a str),
    Enter {
        shift: bool,
    },
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    DeleteWord,
    DeleteLine,
    Escape,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    None,
    Changed,
    Send,
    Leave,
}

/// One draft. `cursor` is a byte offset on a char boundary; the preedit is never part of
/// `text` until the input method commits it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Composer {
    pub text: String,
    pub cursor: usize,
    preedit: Option<String>,
}

/// The editing keys of any text input, spelled as `edit_key` looks them up.
pub const EDIT_KEYS: &[local::Key<Key<'static>>] = &[
    k(&["backspace", "ctrl+h"], Key::Backspace, "Delete back"),
    k(&["delete"], Key::Delete, "Delete forward"),
    k(&["left"], Key::Left, "Caret left"),
    k(&["right"], Key::Right, "Caret right"),
    k(&["home", "ctrl+a"], Key::Home, "Line start"),
    k(&["end", "ctrl+e"], Key::End, "Line end"),
    k(&["ctrl+w"], Key::DeleteWord, "Delete a word"),
    k(&["ctrl+u"], Key::DeleteLine, "Delete to line start"),
];

/// The editing keys of any text input by gpui's key name, Ctrl or not (Emacs-style with Ctrl);
/// `None` for the rest (printable keys come through the input handler).
pub fn edit_key(key: &str, ctrl: bool) -> Option<Key<'static>> {
    match ctrl {
        true => local::find(EDIT_KEYS, &format!("ctrl+{key}")),
        false => local::find(EDIT_KEYS, key),
    }
}

impl Composer {
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    /// Empties the draft for a send and returns what it held.
    pub fn take(&mut self) -> String {
        self.cursor = 0;
        self.preedit = None;
        std::mem::take(&mut self.text)
    }

    /// Puts a failed send back in front of whatever was typed since; caret at the end.
    pub fn restore(&mut self, text: String) {
        self.text = match self.text.is_empty() {
            true => text,
            false => format!("{text}\n{}", self.text),
        };
        self.cursor = self.text.len();
    }

    /// What stays after a command picked from the `/` menu went on its own: `left`, the draft
    /// without the command, in place of the draft (never beside it); caret at the end.
    pub fn keep(&mut self, left: &str) {
        self.text = left.trim().to_string();
        self.cursor = self.text.len();
    }

    pub fn preedit(&self) -> &str {
        self.preedit.as_deref().unwrap_or("")
    }

    /// The input method's composition, shown at the caret on one line.
    pub fn set_preedit(&mut self, text: &str) {
        self.preedit = (!text.is_empty()).then(|| text.replace('\n', " "));
    }

    /// Drops the preedit; true if there was one.
    pub fn cancel_preedit(&mut self) -> bool {
        self.preedit.take().is_some()
    }

    /// What is drawn: the text with the preedit at the caret.
    pub fn shown(&self) -> String {
        let mut s = self.text.clone();
        s.insert_str(self.cursor, self.preedit());
        s
    }

    pub fn key(&mut self, key: Key) -> Action {
        match key {
            Key::Escape if self.cancel_preedit() => {}
            Key::Escape => return Action::Leave,
            Key::Enter { shift: false } if self.is_empty() => return Action::None,
            Key::Enter { shift: false } => return Action::Send,
            Key::Enter { shift: true } => self.insert("\n"),
            Key::Char(s) if s.is_empty() || s.chars().any(char::is_control) => {
                return Action::None;
            }
            Key::Char(s) => self.insert(s),
            Key::Paste(s) => {
                let s = s.replace("\r\n", "\n").replace('\r', "\n");
                let s: String = s
                    .chars()
                    .filter(|&c| !c.is_control() || c == '\n' || c == '\t')
                    .collect();
                if s.is_empty() {
                    return Action::None;
                }
                self.insert(&s);
            }
            Key::Backspace => self.cut(self.prev(), self.cursor),
            Key::Delete => self.cut(self.cursor, self.next()),
            Key::Left => self.cursor = self.prev(),
            Key::Right => self.cursor = self.next(),
            Key::Home => self.cursor = self.line_start(self.cursor),
            Key::End => self.cursor = self.line_end(self.cursor),
            Key::Up => self.cursor = self.up(),
            Key::Down => self.cursor = self.down(),
            Key::DeleteWord => self.cut(self.word_start(), self.cursor),
            Key::DeleteLine => self.cut(self.line_start(self.cursor), self.cursor),
        }
        Action::Changed
    }

    /// The line the caret is on (what normal mode's `yy` takes).
    pub fn line(&self) -> &str {
        &self.text[self.line_start(self.cursor)..self.line_end(self.cursor)]
    }

    /// Normal mode's `i a A o`: the caret to the draft's end, as each did in the old app.
    pub fn caret_to_end(&mut self) {
        self.cursor = self.text.len();
    }

    /// Normal mode's `p` / `P`: the clipboard's text after / before the caret's character.
    pub fn put(&mut self, s: &str, after: bool) -> Action {
        if after {
            self.cursor = self.next();
        }
        self.key(Key::Paste(s))
    }

    fn insert(&mut self, s: &str) {
        self.text.insert_str(self.cursor, s);
        self.cursor += s.len();
    }

    fn cut(&mut self, from: usize, to: usize) {
        self.text.replace_range(from..to, "");
        self.cursor = from;
    }

    fn prev(&self) -> usize {
        self.text[..self.cursor]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.text[self.cursor..]
            .chars()
            .next()
            .map_or(self.cursor, |c| self.cursor + c.len_utf8())
    }

    fn line_start(&self, at: usize) -> usize {
        self.text[..at].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self, at: usize) -> usize {
        self.text[at..]
            .find('\n')
            .map_or(self.text.len(), |i| at + i)
    }

    fn column(&self) -> usize {
        self.text[self.line_start(self.cursor)..self.cursor]
            .chars()
            .count()
    }

    fn at_column(&self, start: usize, column: usize) -> usize {
        let end = self.line_end(start);
        self.text[start..end]
            .char_indices()
            .nth(column)
            .map_or(end, |(i, _)| start + i)
    }

    fn up(&self) -> usize {
        let start = self.line_start(self.cursor);
        if start == 0 {
            return 0;
        }
        self.at_column(self.line_start(start - 1), self.column())
    }

    fn down(&self) -> usize {
        let end = self.line_end(self.cursor);
        if end == self.text.len() {
            return end;
        }
        self.at_column(end + 1, self.column())
    }

    /// Ctrl-w: back over trailing blanks, then to the previous word break.
    fn word_start(&self) -> usize {
        let before = &self.text[..self.cursor];
        let trimmed = before.trim_end_matches([' ', '\t']);
        let breaks = |c: char| c.is_whitespace() || "./,:;()[]{}".contains(c);
        let cut = trimmed.rfind(breaks).map_or(0, |i| i + 1);
        if cut == trimmed.len() && cut > 0 {
            cut - 1
        } else {
            cut
        }
    }
}

#[cfg(test)]
#[path = "composer_tests.rs"]
mod tests;
