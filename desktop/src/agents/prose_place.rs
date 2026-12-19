//! The blocks of a text with the source lines each comes from (a note's caret and clicks are mapped through them).

use std::ops::Range;

use pulldown_cmark::{Event, Parser, Tag};

use super::{Block, Walk, drawn, links, options};

/// The blocks of `markdown` and each one's first and last source line (1-based).
pub fn placed(markdown: &str) -> (Vec<Block>, Vec<(usize, usize)>) {
    let text = drawn::undraw(markdown);
    let starts: Vec<usize> = std::iter::once(0)
        .chain(text.match_indices('\n').map(|(i, _)| i + 1))
        .collect();
    let line = |byte: usize| starts.partition_point(|&s| s <= byte);
    let lines = |r: &Range<usize>| (line(r.start), line(r.end.max(r.start + 1) - 1));
    let mut walk = Walk::default();
    let mut at = Vec::new();
    // the source read since the last block was kept
    let mut seen: Option<Range<usize>> = None;
    for (event, range) in Parser::new_ext(&text, options()).into_offset_iter() {
        let takes = own(&event, &range);
        let closes = matches!(event, Event::Rule | Event::DisplayMath(_));
        // a note's lines stay lines of their own
        walk.event(match event {
            Event::SoftBreak => Event::HardBreak,
            event => event,
        });
        if walk.out.len() > at.len() {
            // a callout's title line is drawn by its own start
            let itself = seen.is_none() && takes.is_some();
            let before = seen.take().or_else(|| takes.clone()).unwrap_or(range);
            at.resize(walk.out.len(), lines(&before));
            if let (true, Some(r), Some(last)) = (closes, &takes, at.last_mut()) {
                *last = lines(r);
                continue;
            }
            if itself {
                continue;
            }
        }
        if let Some(r) = takes {
            let was = seen.take().unwrap_or_else(|| r.clone());
            seen = Some(was.start.min(r.start)..was.end.max(r.end));
        }
    }
    walk.flush();
    if let Some(r) = seen.filter(|_| walk.out.len() > at.len()) {
        at.push(lines(&r));
    }
    at.resize(walk.out.len(), (starts.len(), starts.len()));
    links::autolink(&mut walk.out);
    (walk.out, at)
}

/// What of the source an event is for the block being read: a leaf block or inline all of it, an
/// item or a callout its first line (what it holds comes after), an end nothing.
fn own(event: &Event, range: &Range<usize>) -> Option<Range<usize>> {
    match event {
        Event::End(_) => None,
        Event::Start(Tag::Item | Tag::BlockQuote(Some(_)) | Tag::FootnoteDefinition(_)) => {
            Some(range.start..range.start + 1)
        }
        Event::Start(Tag::List(_) | Tag::BlockQuote(None)) => None,
        _ => Some(range.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::placed;

    #[test]
    fn each_block_knows_its_lines() {
        let md = "# T\n\npara one\nstill\n- a\n  - b\n- [ ] c\n\n> q\n> r\n\n```rs\nx\n```\n\n\
                  | a |\n|---|\n| 1 |\n\n---\n> [!NOTE]\n> in\n\nend";
        let (blocks, at) = placed(md);
        let want = [
            (1, 1),
            (3, 4),
            (5, 5),
            (6, 6),
            (7, 7),
            (9, 10),
            (12, 14),
            (16, 18),
            (20, 20),
            (21, 21),
            (22, 22),
            (24, 24),
        ];
        assert_eq!(at, want);
        assert_eq!(
            blocks,
            super::super::blocks(&md.replace("one\n", "one  \n").replace("> q\n", "> q  \n"))
        );
    }
}
