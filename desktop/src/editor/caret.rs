//! The rich view's caret (iter-864's md/caret.rs, links.rs): a click puts nvim's cursor on the text under it, `gj`/`gk` move it one drawn line, `gx` follows the link under it; the drawn text of a block mapped back to the note's lines and forth.

use std::cmp::Ordering::Equal;
use std::rc::Rc;

use gpui::{Pixels, Point, point, px};

use super::live::Read;
use crate::agents::prose::{Block, Span, spans_of};
use crate::agents::prose_text::{Hit, Sel};
use crate::agents::sel_hit::hit;
use crate::agents::sel_units::block_unit;

/// Where each drawn character of `shown` is in `src`: each found in order after the one before
/// (Markdown's marks and a link's address skipped; a space matches any blank); a character the source lacks stays at the place reached.
pub fn walk(src: &str, shown: &str) -> Vec<(usize, usize)> {
    let mut at = 0;
    let mut out = Vec::new();
    for (i, c) in shown.char_indices() {
        // past a link's address: its letters are not drawn
        if !src[at..].starts_with(c)
            && src[at..].starts_with("](")
            && let Some(end) = src[at..].find(')')
        {
            at += end + 1;
        }
        let found = match c {
            '\n' => src[at..].find(c),
            _ if c.is_whitespace() => src[at..].find(char::is_whitespace),
            _ => src[at..].find(c),
        };
        let found = found.map(|k| at + k);
        let here = found.unwrap_or(at);
        out.push((i, here));
        if let Some(k) = found {
            at = k + src[k..].chars().next().map_or(1, char::len_utf8);
        }
    }
    out
}

/// The byte of `src` drawn at byte `off` of `shown`.
pub fn to_source(src: &str, shown: &str, off: usize) -> usize {
    let pairs = walk(src, shown);
    let found = pairs.iter().find(|(i, _)| *i >= off).map(|p| p.1);
    found.unwrap_or_else(|| pairs.last().map_or(0, |p| p.1 + 1).min(src.len()))
}

/// The byte of `shown` where byte `off` of `src` is drawn (the next drawn one after a mark).
pub fn to_shown(src: &str, shown: &str, off: usize) -> usize {
    let pairs = walk(src, shown);
    let found = pairs.iter().find(|(_, s)| *s >= off).map(|p| p.0);
    found.unwrap_or(shown.len())
}

/// A place in the note: line (1-based) and byte column (0-based).
pub type At = (usize, usize);

/// Whether a block draws its source's lines as they are, and from which of them: front matter
/// and the caret's block opened as source whole, a code block past its fence.
fn as_written(block: &Block, first: &str) -> Option<usize> {
    match block {
        Block::Meta(_) => Some(0),
        Block::Code { lines, .. } => {
            let fence = first.trim_start().trim_start_matches(['>', ' ']);
            let fenced = fence.starts_with("```") || fence.starts_with("~~~");
            let opened = lines.first().is_some_and(|l| l == first);
            Some(usize::from(fenced && !opened))
        }
        _ => None,
    }
}

/// The note's place drawn at byte `off` of block `block`'s text.
pub fn place(lines: &[String], read: &Read, block: usize, off: usize) -> Option<At> {
    let shown = block_unit(block, read.blocks.get(block)?)?.text;
    let (first, last) = *read.src.at.get(block)?;
    let before = shown.get(..off.min(shown.len()))?;
    if let Some(skip) = as_written(&read.blocks[block], lines.get(first - 1)?) {
        let line = first + skip + before.matches('\n').count();
        let drawn = before.rsplit('\n').next().unwrap_or("");
        let whole = shown.lines().nth(line - first - skip).unwrap_or("");
        let text = lines.get(line - 1)?;
        let tabs = text.len() + 3 * text.matches('\t').count();
        // an indented block's lines are drawn without their indent
        let cut = tabs.saturating_sub(whole.len());
        return Some((line, untab(text, cut + drawn.len())));
    }
    let src = lines.get(first - 1..last)?.join("\n");
    let byte = to_source(&src, &shown, off);
    let before = &src[..byte.min(src.len())];
    let line = first + before.matches('\n').count();
    let col = before
        .rfind('\n')
        .map_or(before.len(), |n| before.len() - n - 1);
    Some((line, col))
}

/// The byte of `text` drawn at `col` once its tabs are four spaces.
fn untab(text: &str, col: usize) -> usize {
    let mut x = 0;
    let found = text.char_indices().find(|(_, c)| {
        x += if *c == '\t' { 4 } else { c.len_utf8() };
        x > col
    });
    found.map_or(text.len(), |(i, _)| i)
}

/// The block and the byte of its drawn text where the note's place `at` is.
pub fn drawn(lines: &[String], read: &Read, at: At) -> Option<(usize, usize)> {
    let block = read.block_of(at.0)?;
    let shown = block_unit(block, &read.blocks[block])?.text;
    let (first, last) = read.src.at[block];
    let line = lines.get(at.0 - 1)?;
    let col = at.1.min(line.len());
    if let Some(skip) = as_written(&read.blocks[block], lines.get(first - 1)?) {
        let Some(row) = (at.0 - first).checked_sub(skip) else {
            return Some((block, 0));
        };
        let Some(whole) = shown.split('\n').nth(row) else {
            return Some((block, shown.len()));
        };
        let wide = |s: &str| s.len() + 3 * s.matches('\t').count();
        let cut = wide(line).saturating_sub(whole.len());
        let before: usize = shown.split('\n').take(row).map(|l| l.len() + 1).sum();
        let col = wide(line.get(..col)?).saturating_sub(cut);
        return Some((block, before + col.min(whole.len())));
    }
    let src = lines.get(first - 1..last)?.join("\n");
    let skip: usize = lines[first - 1..at.0 - 1].iter().map(|l| l.len() + 1).sum();
    Some((block, to_shown(&src, &shown, skip + col)))
}

/// The link drawn at byte `off` of block `block`.
pub fn link_at(blocks: &[Rc<Block>], block: usize, off: usize) -> Option<String> {
    let spans: &[Span] = spans_of(blocks.get(block)?)?;
    let mut at = 0;
    spans.iter().find_map(|s| {
        let range = at..at + s.text.len();
        at = range.end;
        s.style.link.clone().filter(|_| range.contains(&off))
    })
}

/// The block and drawn byte under `p` (the nearest text when `p` is between blocks).
pub fn under(sel: &Sel, p: Point<Pixels>) -> Option<(usize, usize)> {
    // a note has no row marks: its texts are where they were painted
    let pos = hit(&sel.hits.borrow(), p, (false, false), |_| {
        Some(Point::default())
    })?;
    Some((pos.unit, pos.off))
}

/// The block and drawn byte one drawn line above (`down` false) or below byte `off` of
/// `block`, at the same x: on its own text when it has another line there, else on the
/// nearest text past it.
pub fn line_step(sel: &Sel, block: usize, off: usize, down: bool) -> Option<(usize, usize)> {
    let hits = sel.hits.borrow();
    let h = hits
        .iter()
        .filter(|h| h.unit == block && h.base <= off)
        .max_by_key(|h| h.base)?;
    let p = h.layout.position(off - h.base)?;
    let lh = h.layout.line_height();
    let y = if down { p.y + lh * 1.5 } else { p.y - lh * 0.5 };
    let take = |h: &Hit, y: Pixels| {
        let i = h.layout.index(point(p.x, y), false);
        (h.unit, h.base + i)
    };
    if h.layout
        .bounds()
        .contains(&point(h.layout.bounds().origin.x, y))
    {
        return Some(take(h, y));
    }
    let edge = |h: &Hit| {
        let b = h.layout.bounds();
        match down {
            true => f32::from(b.origin.y),
            false => -f32::from(b.origin.y + b.size.height),
        }
    };
    let past = |o: &&Hit| match down {
        true => o.layout.bounds().origin.y >= p.y + lh,
        false => o.layout.bounds().bottom() <= p.y,
    };
    let dx = |o: &Hit| {
        let b = o.layout.bounds();
        f32::from((b.origin.x - p.x).max(p.x - b.right()).max(px(0.0)))
    };
    let next = hits.iter().filter(past).min_by(|a, b| {
        (edge(a), dx(a))
            .partial_cmp(&(edge(b), dx(b)))
            .unwrap_or(Equal)
    })?;
    let b = next.layout.bounds();
    let y = if down {
        b.origin.y + lh * 0.5
    } else {
        b.bottom() - lh * 0.5
    };
    Some(take(next, y))
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::{drawn, link_at, place, to_shown, to_source};
    use crate::agents::prose::blocks;
    use crate::editor::live::Read;

    fn note(s: &str) -> Vec<String> {
        s.lines().map(String::from).collect()
    }

    #[test]
    fn drawn_bytes_map_to_the_source_and_back() {
        let (src, shown) = ("a **b** [docs](https://x.dev) c", "a b docs c");
        let cases = [(0, 0), (2, 4), (4, 9), (9, 30), (99, 31)];
        for (off, want) in cases {
            assert_eq!(to_source(src, shown, off), want, "to source {off}");
        }
        let back = [(0, 0), (2, 2), (4, 2), (9, 4), (30, 9)];
        for (off, want) in back {
            assert_eq!(to_shown(src, shown, off), want, "to shown {off}");
        }
    }

    #[test]
    fn a_click_lands_on_its_line_and_column() {
        let lines = note("# Title\n\nfirst *para*\nstill first\n\n- [ ] tea\n- milk");
        let b = Read::of(&lines, None);
        assert_eq!(b.src.at[1], (3, 4));
        let cases = [
            (0, 2, Some((1, 4))),
            (1, 6, Some((3, 7))),
            (1, 11, Some((4, 0))),
            (2, 1, Some((6, 7))),
            (3, 0, Some((7, 2))),
        ];
        for (block, off, want) in cases {
            assert_eq!(place(&lines, &b, block, off), want, "{block}:{off}");
        }
        assert_eq!(drawn(&lines, &b, (3, 7)), Some((1, 6)));
        assert_eq!(drawn(&lines, &b, (4, 0)), Some((1, 11)));
        assert_eq!(drawn(&lines, &b, (2, 0)), None);
    }

    #[test]
    fn the_link_under_the_caret() {
        let b: Vec<_> = blocks("see [docs](https://x.dev) and [Home](</v/Home.md>)")
            .into_iter()
            .map(Rc::new)
            .collect();
        let cases = [
            (3, None),
            (4, Some("https://x.dev")),
            (8, None),
            (13, Some("/v/Home.md")),
        ];
        for (off, want) in cases {
            assert_eq!(link_at(&b, 0, off).as_deref(), want, "{off}");
        }
    }

    #[test]
    fn code_maps_line_for_line() {
        let lines = note("---\ntags: a\n---\n```rs\n\tx = 1\n}\n```");
        let read = Read::of(&lines, None);
        let cases = [
            ((2, 3), Some((0, 7))),
            ((4, 0), Some((1, 0))),
            ((5, 1), Some((1, 4))),
            ((6, 1), Some((1, 11))),
            ((7, 2), Some((1, 11))),
        ];
        for (at, want) in cases {
            assert_eq!(drawn(&lines, &read, at), want, "{at:?}");
        }
        assert_eq!(place(&lines, &read, 1, 4), Some((5, 1)));
        assert_eq!(place(&lines, &read, 1, 10), Some((6, 0)));
        assert_eq!(place(&lines, &read, 0, 7), Some((2, 3)));
    }
}
