//! Selecting the thread's text with the mouse, without a window: a place is a `Pos` (row, unit,
//! byte of the unit's text, `sel_units`); the word and line a double or triple click takes,
//! where a press becomes a drag.

use std::ops::Range;

/// A place in the thread: the row, its unit (a reply's block index), a byte of the unit's text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Pos {
    pub row: usize,
    pub unit: usize,
    pub off: usize,
}

/// A drag's or a double / triple click's selection, from `anchor` to `head` (either order).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Pos,
    pub head: Pos,
}

impl Selection {
    pub fn at(anchor: Pos, head: Pos) -> Selection {
        Selection { anchor, head }
    }

    pub fn ordered(&self) -> (Pos, Pos) {
        match self.anchor <= self.head {
            true => (self.anchor, self.head),
            false => (self.head, self.anchor),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.anchor == self.head
    }

    /// The selected bytes of unit (`row`, `unit`) whose text is `len` long.
    pub fn in_unit(&self, row: usize, unit: usize, len: usize) -> Option<Range<usize>> {
        let (a, b) = self.ordered();
        let here = (row, unit);
        if self.is_empty() || here < (a.row, a.unit) || here > (b.row, b.unit) {
            return None;
        }
        let s = if here == (a.row, a.unit) {
            a.off.min(len)
        } else {
            0
        };
        let e = if here == (b.row, b.unit) {
            b.off.min(len)
        } else {
            len
        };
        (s < e).then_some(s..e)
    }
}

pub fn floor_char(s: &str, mut i: usize) -> usize {
    i = i.min(s.len());
    while !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn class(c: char) -> u8 {
    match c {
        c if c.is_alphanumeric() || c == '_' => 0,
        c if c.is_whitespace() => 1,
        _ => 2,
    }
}

/// Double click: the word around byte `at` (letters, digits and `_`, or blanks; any other
/// character alone).
pub fn word_at(text: &str, at: usize) -> Range<usize> {
    let at = floor_char(text, at);
    let next = text[at..].chars().next();
    let Some(c) = next.or_else(|| text[..at].chars().next_back()) else {
        return at..at;
    };
    let at = if at == text.len() {
        at - c.len_utf8()
    } else {
        at
    };
    let k = class(c);
    if k == 2 {
        return at..at + c.len_utf8();
    }
    let before = text[..at].char_indices().rev();
    let start = before.take_while(|&(_, c)| class(c) == k).last();
    let end = text[at..].char_indices().find(|&(_, c)| class(c) != k);
    start.map_or(at, |(i, _)| i)..end.map_or(text.len(), |(i, _)| at + i)
}

/// Triple click: the line around byte `at` of a code block, a table or a bubble, else the
/// whole unit.
pub fn line_at(text: &str, lines: bool, at: usize) -> Range<usize> {
    if !lines {
        return 0..text.len();
    }
    let at = floor_char(text, at);
    let s = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let e = text[at..].find('\n').map_or(text.len(), |i| at + i);
    s..e
}

/// While a drag is held at `y`, how far a frame the thread scrolls: past the top (< 0) or
/// the bottom (> 0), faster the farther out.
pub fn edge_speed(y: f32, top: f32, bottom: f32) -> f32 {
    let step = |past: f32| (4.0 + past / 4.0).min(40.0);
    match y {
        y if y < top => -step(top - y),
        y if y > bottom => step(y - bottom),
        _ => 0.0,
    }
}

/// A press that moved this far (logical px) is a drag (a selection), not a click.
pub fn is_drag(from: (f32, f32), to: (f32, f32)) -> bool {
    (to.0 - from.0).hypot(to.1 - from.1) >= 3.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn units_in_range() {
        let p = |row, unit, off| Pos { row, unit, off };
        let sel = Selection::at(p(2, 1, 4), p(0, 3, 2));
        assert_eq!(sel.in_unit(0, 3, 10), Some(2..10));
        assert_eq!(sel.in_unit(1, 0, 7), Some(0..7));
        assert_eq!(sel.in_unit(2, 1, 9), Some(0..4));
        assert_eq!(sel.in_unit(2, 2, 9), None);
    }

    #[test]
    fn words_and_drags() {
        let t = "let x_1 = foo(bar);";
        assert_eq!(&t[word_at(t, 5)], "x_1");
        assert_eq!(&t[word_at(t, 13)], "(");
        assert_eq!(&t[word_at(t, 3)], " ");
        assert_eq!(&t[word_at(t, t.len())], ";");
        let c = "a\nbc d\ne";
        assert_eq!(&c[line_at(c, true, 4)], "bc d");
        assert_eq!(&c[line_at(c, false, 4)], c);
        assert_eq!(edge_speed(50.0, 40.0, 600.0), 0.0);
        assert_eq!(edge_speed(20.0, 40.0, 600.0), -9.0);
        assert_eq!(edge_speed(900.0, 40.0, 600.0), 40.0);
        assert!(!is_drag((10.0, 10.0), (11.0, 12.0)));
        assert!(is_drag((10.0, 10.0), (14.0, 10.0)));
    }
}
