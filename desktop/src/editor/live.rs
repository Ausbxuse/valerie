//! The note as it is drawn while edited (iter-864's live view; no gpui): the caret's block opened: the caret's line's Markdown marks shown, a selected line's all, a line's leading marks (`- [ ]`, `>`) hung in their slot so no word moves.

use std::rc::Rc;

use super::caret::{At, drawn};
use super::live_marks::lead;
use super::live_open::{mark, opened};
pub use super::read::{Kept, Read};
use crate::agents::mouse_sel::{Pos, Selection};
use crate::agents::prose::{Block, Marker, spans_mut};
use crate::agents::sel_units::block_unit;

/// Whether a block's leading marks have a slot of their own beside its text.
fn hangs(b: &Block) -> bool {
    matches!(
        b,
        Block::Item { .. } | Block::Quote(..) | Block::Callout { .. }
    )
}

/// Where the caret is drawn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    /// Byte `off` of block `block`'s text, `back` characters before it on the hung marks.
    Text {
        block: usize,
        off: usize,
        back: usize,
    },
    /// On a blank line (or a block with no text), after block `after`.
    Gap { after: Option<usize> },
}

/// The note to draw: its blocks with the caret's opened, the marks hung before that block's
/// text, the caret and the visual selection.
#[derive(Default)]
pub struct Live {
    pub read: Read,
    /// The note with nothing opened: what its rows' heights are kept for.
    pub base: Rc<Read>,
    pub hung: Option<(usize, String)>,
    pub caret: Option<Spot>,
    pub picked: Option<Selection>,
}

impl Live {
    /// `at`: nvim's cursor (none: no caret, nothing opened); `typing`: insert mode; `from`: the
    /// visual selection's other end and whether it takes whole lines.
    pub fn of(
        read: &Rc<Read>,
        lines: &[String],
        at: Option<At>,
        typing: bool,
        from: Option<(At, bool)>,
    ) -> Live {
        let mut live = Live {
            read: Read::clone(read),
            base: read.clone(),
            ..Live::default()
        };
        let Some(at) = at.filter(|a| (1..=lines.len()).contains(&a.0)) else {
            return live;
        };
        let picked = from.map(|((l, _), _)| (l.min(at.0), l.max(at.0)));
        let Some(block) = read.block_of(at.0) else {
            let after = read.src.at.iter().rposition(|(_, b)| *b < at.0);
            live.caret = Some(Spot::Gap { after });
            live.mark(lines, (None, at), picked);
            live.picked = from.and_then(|f| live.selection(lines, at, f));
            return live;
        };
        let back = live.open(lines, block, at, typing, picked);
        live.caret = Some(match drawn(lines, &live.read, at) {
            Some((block, off)) => Spot::Text { block, off, back },
            None => Spot::Gap {
                after: block.checked_sub(1),
            },
        });
        live.picked = from.and_then(|f| live.selection(lines, at, f));
        live
    }

    /// Shows block `block`'s source where the caret needs it; the caret's characters before
    /// the block's text.
    fn open(
        &mut self,
        lines: &[String],
        block: usize,
        at: At,
        typing: bool,
        picked: Option<(usize, usize)>,
    ) -> usize {
        let (first, last) = self.read.src.at[block];
        let src = &lines[first - 1..last];
        let fence = last > first && (at.0 == first || at.0 == last);
        let b = Rc::make_mut(&mut self.read.blocks[block]);
        match b {
            Block::Code { .. } | Block::Figure { .. } if typing || fence => {
                *b = Block::Code {
                    lang: String::new(),
                    lines: src.to_vec(),
                };
                return 0;
            }
            Block::Rule => {
                *b = Block::Para(vec![mark(&src.join("\n"))]);
                return 0;
            }
            Block::Image(_) if typing => {
                *b = Block::Para(vec![mark(&src.join("\n"))]);
                return 0;
            }
            Block::Callout {
                head: true, spans, ..
            } => {
                *spans = vec![mark(&src[0])];
                return 0;
            }
            _ => {}
        }
        self.mark(lines, (Some(block), at), picked);
        let first_line = &src[0];
        let lead = lead(first_line);
        if !hangs(&self.read.blocks[block]) || at.0 != first || lead == 0 {
            return 0;
        }
        if let Block::Item { marker, .. } = Rc::make_mut(&mut self.read.blocks[block]) {
            *marker = Marker::None;
        }
        self.hung = Some((block, first_line[..lead].trim().to_owned()));
        first_line.get(at.1..lead).map_or(0, |s| s.chars().count())
    }

    /// Puts Markdown's marks back in the texts: all of the caret's line (in `block`), or of the
    /// `picked` lines (first, last).
    fn mark(
        &mut self,
        lines: &[String],
        (block, at): (Option<usize>, At),
        picked: Option<(usize, usize)>,
    ) {
        for (i, &(first, last)) in self.read.src.at.iter().enumerate() {
            let (lo, hi) = match picked {
                Some((lo, hi)) => (lo.max(first), hi.min(last)),
                None if block == Some(i) => (at.0, at.0),
                None => continue,
            };
            if lo > hi {
                continue;
            }
            let b = Rc::make_mut(&mut self.read.blocks[i]);
            let hangs = hangs(b);
            let Some(spans) = spans_mut(b) else {
                continue;
            };
            let src = &lines[first - 1..last];
            let start = |l: usize| src[..l - first].iter().map(|l| l.len() + 1).sum::<usize>();
            let from = if hangs { lead(&src[0]) } else { 0 };
            let caret = match block == Some(i) {
                true => start(at.0) + at.1.min(lines[at.0 - 1].len()),
                false => usize::MAX,
            };
            let line = start(lo)..start(hi) + lines[hi - 1].len();
            *spans = opened(spans, &src.join("\n"), (caret, line, from));
        }
    }

    /// The visual selection from `from` to the caret, its last character with it.
    pub fn selection(
        &self,
        lines: &[String],
        at: At,
        (from, whole): (At, bool),
    ) -> Option<Selection> {
        let (a, b) = if from <= at { (from, at) } else { (at, from) };
        let end = lines.get(b.0 - 1)?;
        let next = end.get(b.1..).and_then(|s| s.chars().next());
        let a = if whole { (a.0, 0) } else { a };
        let b = match whole {
            true => (b.0, end.len()),
            false => (b.0, b.1 + next.map_or(0, char::len_utf8)),
        };
        let pos = |(unit, off)| Pos { row: 0, unit, off };
        let start = drawn(lines, &self.read, a).or_else(|| {
            let next = self.read.src.at.iter().position(|r| r.0 >= a.0)?;
            Some((next, 0))
        })?;
        let stop = drawn(lines, &self.read, b).or_else(|| {
            let last = self.read.src.at.iter().rposition(|r| r.1 <= b.0)?;
            let text = block_unit(last, &self.read.blocks[last]).map_or(0, |u| u.text.len());
            Some((last, text))
        })?;
        Some(Selection::at(pos(start), pos(stop))).filter(|s| s.anchor < s.head)
    }
}

#[cfg(test)]
#[path = "live_tests.rs"]
mod tests;
