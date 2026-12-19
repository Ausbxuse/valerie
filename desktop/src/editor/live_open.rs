//! A note's text opened at the caret: the Markdown marks of its line put back among the drawn words.

use super::caret::walk;
use super::live_marks::lead;
use crate::agents::prose::{Span, Style};

/// Source text drawn as Markdown's own marks.
pub fn mark(text: &str) -> Span {
    Span {
        // a line's end inside a paragraph is drawn as a space
        text: text.replace('\n', " "),
        style: Style {
            mark: true,
            ..Style::default()
        },
    }
}

/// `spans` with the source marks of the caret's `line` (bytes of `src`) as spans of their own:
/// every mark on the line from `from` on, a heading's `#`s with them; its math as its source.
pub fn opened(
    spans: &[Span],
    src: &str,
    (caret, line, from): (usize, std::ops::Range<usize>, usize),
) -> Vec<Span> {
    let shown: String = spans.iter().map(|s| s.text.as_str()).collect();
    let places = walk(src, &shown);
    let head = if from == 0 { lead(src) } else { from };
    let end_of = |i: usize| places.get(i).map_or(src.len(), |p| p.1);
    let width = |i: usize| src[end_of(i)..].chars().next().map_or(0, char::len_utf8);
    // blanks at a line's end are not drawn, but one just typed is
    let typed = |r: &std::ops::Range<usize>| {
        let blank = src[r.clone()].chars().all(|c| c == ' ' || c == '\t');
        blank && r.start < caret && caret <= r.end
    };
    let here = |r: &std::ops::Range<usize>| r.start >= line.start && r.end <= line.end + 1;
    let put = |out: &mut Vec<Span>, r: std::ops::Range<usize>| {
        if typed(&r) {
            let (text, style) = (src[r].to_owned(), Style::default());
            out.push(Span { text, style });
        } else if !r.is_empty() && here(&r) {
            out.push(mark(&src[r]));
        }
    };
    let (mut out, mut at, mut k) = (Vec::new(), from, 0_usize);
    for s in spans {
        let mut text = String::new();
        let style = match s.style.math && here(&(end_of(k)..end_of(k))) {
            true => Style {
                code: true,
                ..Style::default()
            },
            false => s.style.clone(),
        };
        for c in s.text.chars() {
            let p = end_of(k);
            if p > at {
                if !text.is_empty() {
                    let text = std::mem::take(&mut text);
                    out.push(Span {
                        text,
                        style: style.clone(),
                    });
                }
                if at < head && head < p {
                    put(&mut out, at..head);
                    at = head;
                }
                put(&mut out, at..p);
            }
            text.push(c);
            at = at.max(p + width(k));
            k += 1;
        }
        out.push(Span { text, style });
    }
    let tail = line.end.max(at).min(src.len());
    put(&mut out, at..tail);
    out
}
