//! What a copy shows: the copied cells flash (nvim's `on_yank`) and a note in the column's corner says "Copied 3 lines", fading out; other short notes (a `prefix :` answer) fade there too.

use std::time::Duration;

use gpui::{Animation, AnimationExt, AnyElement, ElementId, div, prelude::*, px};

use crate::fonts::SANS;
use crate::theme::{Theme, size as sz};

/// How long the copied cells flash (nvim's `on_yank` is 150 ms).
const FLASH: Duration = Duration::from_millis(200);
/// The wash's opacity at the copy.
const FLASH_ALPHA: f32 = 0.35;
/// How long the note stays before it is gone.
const NOTE: Duration = Duration::from_millis(1800);

/// The last copy: its note, the view cells it took as (row, first column, last column), and a
/// count that restarts the animations for each copy.
#[derive(Default)]
pub struct Copied {
    note: String,
    spans: Vec<(usize, usize, usize)>,
    seq: usize,
}

/// The note for a copy: "Copied 3 lines", or for one line "Copied 42 chars" (trailing blank
/// lines don't count).
pub fn note(text: &str) -> String {
    let mut lines: Vec<&str> = text.split('\n').collect();
    while lines.len() > 1 && lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    match lines.as_slice() {
        [one] => {
            let n = one.trim_end_matches('\r').chars().count();
            format!("Copied {n} char{}", if n == 1 { "" } else { "s" })
        }
        many => format!("Copied {} lines", many.len()),
    }
}

/// The wash's opacity at `t` (0 at the copy, 1 at the end): falling ever faster, so it reads
/// as a flash, not a slow dim.
pub fn flash_alpha(t: f32) -> f32 {
    let s = t.clamp(0.0, 1.0);
    FLASH_ALPHA * (1.0 - s * s)
}

/// The note's opacity at `t`: shown, then gone over the last quarter.
fn note_alpha(t: f32) -> f32 {
    ((1.0 - t.clamp(0.0, 1.0)) * 4.0).min(1.0)
}

impl Copied {
    pub fn show(&mut self, text: &str, spans: Vec<(usize, usize, usize)>) {
        self.note = note(text);
        self.spans = spans;
        self.seq += 1;
    }

    /// A note alone in the corner (iter-864's bar note: a tmux answer, a missing command).
    pub fn say(&mut self, note: String) {
        self.note = note;
        self.spans.clear();
        self.seq += 1;
    }

    /// The flash over the copied cells and the note, as layers over the column's page.
    pub fn layers(&self, cell_w: f32, theme: &Theme) -> Vec<AnyElement> {
        if self.seq == 0 {
            return Vec::new();
        }
        let wash = theme.sel;
        let mut out: Vec<AnyElement> = self
            .spans
            .iter()
            .enumerate()
            .map(|(i, &(row, c0, c1))| {
                div()
                    .absolute()
                    .left(px(sz::TERM_PAD_X + c0 as f32 * cell_w))
                    .top(px(sz::TERM_PAD_Y + row as f32 * sz::TERM_LINE))
                    .w(px((c1 + 1 - c0) as f32 * cell_w))
                    .h(px(sz::TERM_LINE))
                    .with_animation(
                        ElementId::NamedInteger("copy-flash".into(), ((self.seq << 16) | i) as u64),
                        Animation::new(crate::motion::scaled(FLASH)),
                        move |d, t| d.bg(wash.opacity(flash_alpha(t))),
                    )
                    .into_any_element()
            })
            .collect();
        let note = div()
            .absolute()
            .right(px(sz::TERM_PAD_X))
            .bottom(px(sz::TERM_PAD_Y))
            .font_family(SANS)
            .text_size(px(sz::TERM_FONT))
            .text_color(theme.text_3)
            .child(self.note.clone())
            .with_animation(
                ElementId::NamedInteger("copy-note".into(), self.seq as u64),
                Animation::new(crate::motion::scaled(NOTE)),
                |d, t| d.opacity(note_alpha(t)),
            );
        out.push(note.into_any_element());
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{flash_alpha, note, note_alpha};

    #[test]
    fn note_counts_lines_or_chars() {
        let table = [
            ("hello world", "Copied 11 chars"),
            ("x", "Copied 1 char"),
            ("a\nb\nc", "Copied 3 lines"),
            ("a\nb\n\n  \n", "Copied 2 lines"),
            ("one line\n\n", "Copied 8 chars"),
            ("crlf\r\n", "Copied 4 chars"),
        ];
        for (text, want) in table {
            assert_eq!(note(text), want, "{text:?}");
        }
    }

    #[test]
    fn flash_fades_out_and_the_note_after_it() {
        assert!((flash_alpha(0.0) - 0.35).abs() < 1e-6);
        assert!((flash_alpha(0.5) - 0.2625).abs() < 1e-6);
        assert_eq!(flash_alpha(1.0), 0.0);
        assert!(flash_alpha(0.25) > flash_alpha(0.75));
        assert_eq!(
            (note_alpha(0.0), note_alpha(0.75), note_alpha(1.0)),
            (1.0, 1.0, 0.0)
        );
    }
}
