//! One terminal cell as the screen draws it: its text with combining marks, its colours (selection applied) and its attributes; emoji sequences the emulator split over cells joined back into one.

use alacritty_terminal::term::cell::{Cell, Flags};
use gpui::Hsla;

use super::palette::Palette;

const ZWJ: char = '\u{200d}';

/// One drawn cell: its text (with combining marks), colours and attributes; `None` in a row
/// is a wide character's spacer.
pub struct Glyph {
    pub text: String,
    pub fg: Hsla,
    pub bg: Option<Hsla>,
    pub flags: Flags,
}

/// One cell as drawn: its text with combining marks, its colours and attributes.
pub fn glyph(cell: &Cell, pal: &Palette, selected: bool) -> Glyph {
    let (fg, bg) = pal.cell(cell, selected);
    let mut text = String::from(cell.c);
    text.extend(cell.zerowidth().unwrap_or_default());
    let flags = cell.flags;
    Glyph {
        text,
        fg,
        bg,
        flags,
    }
}

fn is_skin_tone(c: char) -> bool {
    matches!(c, '\u{1f3fb}'..='\u{1f3ff}')
}

/// Joins what the emulator split: a skin tone after an emoji (👍🏽) and the parts of a ZWJ
/// sequence (👨‍👩‍👧) go into the first wide cell, drawn there as one glyph; the cells they
/// took become spacers (their ground drawn, nothing on them).
pub fn join_clusters(row: &mut [Option<Glyph>]) {
    let mut c = 0;
    while c < row.len() {
        let wide = row[c]
            .as_ref()
            .is_some_and(|g| g.flags.contains(Flags::WIDE_CHAR));
        if !wide {
            c += 1;
            continue;
        }
        let mut next = c + 1;
        while next < row.len() && row[next].is_none() {
            next += 1;
        }
        let Some(tail) = row.get(next).and_then(Option::as_ref) else {
            break;
        };
        let head = row[c].as_ref().map_or("", |g| g.text.as_str());
        let tone = tail.text.chars().next().is_some_and(is_skin_tone);
        let zwj = head.ends_with(ZWJ) && tail.flags.contains(Flags::WIDE_CHAR);
        if tone || zwj {
            let text = row[next].take().map(|g| g.text).unwrap_or_default();
            if let Some(g) = row[c].as_mut() {
                g.text.push_str(&text);
            }
        } else {
            c = next;
        }
    }
}

#[cfg(test)]
#[path = "glyph_tests.rs"]
mod tests;
