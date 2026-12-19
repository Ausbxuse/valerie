//! The Alt-Tab overview as a machine (iter-864's `AltTab`): one row per window, its columns as
//! cards; Tab/Shift-Tab or j/k walk rows, h/l walk cards, Enter or letting go of Alt picks.

use super::glimpse::Tone;
use crate::keys::local::{self, Key, k};

/// One column of a row: its id in that window's strip, its kind's icon, its words, its width
/// over height as it shows on the stage, and its last lines (read once, when the overview opens).
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub col: u64,
    pub glyph: &'static str,
    pub label: String,
    pub aspect: f32,
    pub lines: Vec<(Tone, String)>,
}

/// How a row's name is tinted: its agent's state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Plain,
    Work,
    Asks,
}

/// One window.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub mark: Mark,
    pub cards: Vec<Card>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    NextRow,
    PrevRow,
    Left,
    Right,
    Pick,
    Close,
}

/// The overview's keys (Alt held or not: the chord's key alone).
pub const KEYS: &[Key<Act>] = &[
    k(&["tab", "j", "down"], Act::NextRow, "Next window"),
    k(&["shift+tab", "k", "up"], Act::PrevRow, "Window before"),
    k(&["h", "left"], Act::Left, "Column left"),
    k(&["l", "right"], Act::Right, "Column right"),
    k(&["enter"], Act::Pick, "Go there (or let go of Alt)"),
    k(&["escape"], Act::Close, "Stay"),
];

/// What a key leaves the overview to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Out {
    Stay,
    Close,
    /// Window `row`, column `col` of its strip.
    Go(usize, u64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Overview {
    pub rows: Vec<Row>,
    pub r: usize,
    pub c: usize,
}

impl Overview {
    /// Opened from window `cur` with its card `col` focused: the next window is selected, as Tab
    /// would (one window: it stays).
    pub fn new(rows: Vec<Row>, cur: usize, col: usize) -> Self {
        let mut o = Overview {
            rows,
            r: cur,
            c: col,
        };
        o.step(1);
        o
    }

    fn step(&mut self, d: isize) {
        let n = self.rows.len().max(1) as isize;
        self.r = (self.r as isize + d).rem_euclid(n) as usize;
        self.clamp();
    }

    fn clamp(&mut self) {
        let cards = self.rows.get(self.r).map_or(0, |r| r.cards.len());
        self.c = self.c.min(cards.saturating_sub(1));
    }

    /// The selected window and column.
    pub fn selected(&self) -> Option<(usize, u64)> {
        let card = self.rows.get(self.r)?.cards.get(self.c)?;
        Some((self.r, card.col))
    }

    fn pick(&self) -> Out {
        self.selected().map_or(Out::Close, |(r, c)| Out::Go(r, c))
    }

    /// A key as `keys::local` spells it (`tab`, `shift+tab`, `j`).
    pub fn key(&mut self, key: &str) -> Out {
        match local::find(KEYS, key) {
            Some(Act::NextRow) => self.step(1),
            Some(Act::PrevRow) => self.step(-1),
            Some(Act::Left) => self.c = self.c.saturating_sub(1),
            Some(Act::Right) => {
                self.c += 1;
                self.clamp();
            }
            Some(Act::Pick) => return self.pick(),
            Some(Act::Close) => return Out::Close,
            None => {}
        }
        Out::Stay
    }

    /// Alt let go: where the selection is.
    pub fn release(&self) -> Out {
        self.pick()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cols: &[u64]) -> Row {
        let card = |&col| Card {
            col,
            glyph: "file",
            label: String::new(),
            aspect: 1.0,
            lines: Vec::new(),
        };
        Row {
            name: "w".into(),
            mark: Mark::Plain,
            cards: cols.iter().map(card).collect(),
        }
    }

    #[test]
    fn starts_on_the_next_window_and_walks() {
        let mut o = Overview::new(vec![row(&[0, 3]), row(&[0]), row(&[0, 1, 2])], 0, 1);
        assert_eq!((o.r, o.c), (1, 0));
        for (key, want, out) in [
            ("tab", (2, 0), Out::Stay),
            ("l", (2, 1), Out::Stay),
            ("l", (2, 2), Out::Stay),
            ("l", (2, 2), Out::Stay),
            ("j", (0, 1), Out::Stay),
            ("shift+tab", (2, 1), Out::Stay),
            ("k", (1, 0), Out::Stay),
            ("h", (1, 0), Out::Stay),
            ("x", (1, 0), Out::Stay),
            ("enter", (1, 0), Out::Go(1, 0)),
            ("escape", (1, 0), Out::Close),
        ] {
            assert_eq!(o.key(key), out, "{key}");
            assert_eq!((o.r, o.c), want, "{key}");
        }
        o.key("j");
        o.key("l");
        assert_eq!(o.release(), Out::Go(2, 1));
    }

    #[test]
    fn one_window_stays() {
        let o = Overview::new(vec![row(&[0, 5])], 0, 1);
        assert_eq!(o.release(), Out::Go(0, 5));
        assert_eq!(Overview::new(Vec::new(), 0, 0).release(), Out::Close);
    }
}
