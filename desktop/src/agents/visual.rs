//! Visual mode on the conversation (`v` / `V`) and `yy`: the thread's text as lines, a cursor
//! that j/k move from an anchor, the selected lines' text, and the "Yanked N lines" note.
//! Pure: the view paints the selected rows and copies the text.

use super::steps::{Body, Row};

/// One line of the thread's words: the row it is in and its text.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub row: usize,
    pub text: String,
}

/// The lines of the rows that hold words (the user's, the agent's, quiet lines).
pub fn lines(rows: &[Row]) -> Vec<Line> {
    let mut out = Vec::new();
    for (row, r) in rows.iter().enumerate() {
        let text = match &r.body {
            Body::User(t) | Body::Reply(t) | Body::Quiet(t) | Body::Unsent(t, _) => t,
            Body::Foot { words, .. } => words,
            _ => continue,
        };
        out.extend(text.lines().map(|l| Line {
            row,
            text: l.to_owned(),
        }));
    }
    out
}

/// The text `yy` takes: the last reply's words.
pub fn last_reply(rows: &[Row]) -> Option<&str> {
    rows.iter().rev().find_map(|r| match &r.body {
        Body::Reply(t) if is_reply(r) => Some(t.as_str()),
        _ => None,
    })
}

/// A reply with words, what `yy` takes.
pub fn is_reply(r: &Row) -> bool {
    matches!(&r.body, Body::Reply(t) if !t.trim().is_empty())
}

/// The note after a yank.
pub fn note(text: &str) -> String {
    let n = text.lines().count().max(1);
    format!("Yanked {n} line{}", if n == 1 { "" } else { "s" })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Visual {
    pub anchor: usize,
    pub cursor: usize,
    /// `V`: whole lines; `v` starts on a line too (the thread has no column cursor).
    pub linewise: bool,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Moved,
    /// Copy the selection and leave.
    Yank,
    Leave,
    /// Not a visual-mode key.
    Ignored,
}

impl Visual {
    /// Starts at line `at` of `n` lines; none when there are no lines.
    pub fn new(n: usize, at: usize, linewise: bool) -> Option<Visual> {
        let at = at.min(n.checked_sub(1)?);
        Some(Visual {
            anchor: at,
            cursor: at,
            linewise,
        })
    }

    /// The selected lines, first to last.
    pub fn range(&self) -> std::ops::RangeInclusive<usize> {
        self.anchor.min(self.cursor)..=self.anchor.max(self.cursor)
    }

    /// A key, `n` lines in all.
    pub fn key(&mut self, key: &str, n: usize) -> Outcome {
        let last = n.saturating_sub(1);
        self.cursor = match key {
            "j" | "down" => (self.cursor + 1).min(last),
            "k" | "up" => self.cursor.saturating_sub(1),
            "G" | "end" => last,
            "home" => 0,
            "o" => std::mem::replace(&mut self.anchor, self.cursor),
            "v" | "V" if self.linewise == (key == "V") => return Outcome::Leave,
            "v" | "V" => {
                self.linewise = key == "V";
                self.cursor
            }
            "y" => return Outcome::Yank,
            "escape" => return Outcome::Leave,
            _ => return Outcome::Ignored,
        };
        Outcome::Moved
    }

    /// The selected text, one line per line.
    pub fn text(&self, lines: &[Line]) -> String {
        let picked = lines.get(self.range()).unwrap_or_default();
        picked
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Whether row `row` holds a selected line.
    pub fn covers(&self, lines: &[Line], row: usize) -> bool {
        let picked = lines.get(self.range()).unwrap_or_default();
        picked.iter().any(|l| l.row == row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        let row = |key: &str, body| Row {
            key: key.into(),
            body,
        };
        vec![
            row("u", Body::User("fix it".into())),
            row("r", Body::Reply("one\ntwo\nthree".into())),
            row("q", Body::Quiet("Thought for 3s".into())),
        ]
    }

    #[test]
    fn lines_and_the_last_reply() {
        let rows = rows();
        let l = lines(&rows);
        assert_eq!(l.len(), 5);
        assert_eq!((l[2].row, l[2].text.as_str()), (1, "two"));
        assert_eq!(last_reply(&rows), Some("one\ntwo\nthree"));
        assert_eq!(note("one\ntwo\nthree"), "Yanked 3 lines");
        assert_eq!(note("x"), "Yanked 1 line");
    }

    #[test]
    fn j_k_extend_and_y_copies() {
        let rows = rows();
        let l = lines(&rows);
        let mut v = Visual::new(l.len(), 1, true).unwrap();
        assert_eq!(v.key("j", l.len()), Outcome::Moved);
        assert_eq!(v.key("j", l.len()), Outcome::Moved);
        assert_eq!(v.text(&l), "one\ntwo\nthree");
        assert!(v.covers(&l, 1) && !v.covers(&l, 0));
        for _ in 0..5 {
            v.key("k", l.len());
        }
        assert_eq!(v.text(&l), "fix it\none");
        assert_eq!(v.key("G", l.len()), Outcome::Moved);
        assert_eq!(v.cursor, 4);
        assert_eq!(v.key("y", l.len()), Outcome::Yank);
        assert_eq!(v.key("x", l.len()), Outcome::Ignored);
        assert_eq!(v.key("V", l.len()), Outcome::Leave);
        assert_eq!(Visual::new(0, 0, false), None);
    }
}
