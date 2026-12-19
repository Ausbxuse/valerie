//! The completion floats' text rules (no gpui): a label's matched characters as ranges, a doc line's highlights clipped and ordered, a Markdown prose line as blink shows it, and word wrap.

use std::ops::Range;

use super::cmp::Span;

/// Matched byte indices as merged byte ranges on char boundaries.
pub fn match_ranges(label: &str, matched: &[usize]) -> Vec<Range<usize>> {
    let mut idx: Vec<usize> = matched
        .iter()
        .copied()
        .filter(|&i| i < label.len())
        .collect();
    idx.sort_unstable();
    idx.dedup();
    let mut out: Vec<Range<usize>> = Vec::new();
    for i in idx {
        let s = (0..=i)
            .rev()
            .find(|&s| label.is_char_boundary(s))
            .unwrap_or(0);
        let e = (i + 1..=label.len())
            .find(|&e| label.is_char_boundary(e))
            .unwrap_or(label.len());
        match out.last_mut() {
            Some(r) if r.end >= s => r.end = r.end.max(e),
            _ => out.push(s..e),
        }
    }
    out
}

/// One line's spans clipped to its text, sorted and not overlapping (as gpui's styled text
/// needs), on char boundaries.
pub fn line_spans<'a>(
    line: &str,
    spans: impl Iterator<Item = &'a Span>,
) -> Vec<(Range<usize>, &'a Span)> {
    let mut sorted: Vec<&Span> = spans.collect();
    sorted.sort_by_key(|s| (s.range.start, s.range.end));
    let (mut out, mut at) = (Vec::new(), 0);
    for s in sorted {
        let mut a = s.range.start.max(at).min(line.len());
        let mut b = s.range.end.min(line.len());
        while a < line.len() && !line.is_char_boundary(a) {
            a += 1;
        }
        while b > a && !line.is_char_boundary(b) {
            b -= 1;
        }
        if b > a {
            out.push((a..b, s));
            at = b;
        }
    }
    out
}

/// A Markdown prose line as blink's float shows it: links as their text, no emphasis or code
/// markers.
pub fn prose(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(i) = rest.find('[') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        match tail
            .find("](")
            .and_then(|c| Some((c, tail[c..].find(')')?)))
        {
            Some((close, end)) => {
                out.push_str(&tail[1..close]);
                rest = &tail[close + end + 1..];
            }
            None => {
                out.push('[');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out.replace("**", "").replace('`', "")
}

/// Word wrap to `cols` characters (a longer word is cut).
pub fn wrap(text: &str, cols: usize) -> Vec<String> {
    let cols = cols.max(1);
    let mut rows = Vec::new();
    let mut cur = String::new();
    for word in text.split(' ') {
        let (cl, wl) = (cur.chars().count(), word.chars().count());
        if !cur.is_empty() && cl + 1 + wl > cols {
            rows.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
        while cur.chars().count() > cols {
            let cut: String = cur.chars().take(cols).collect();
            cur = cur.chars().skip(cols).collect();
            rows.push(cut);
        }
    }
    if !cur.is_empty() || rows.is_empty() {
        rows.push(cur);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matched_bytes_merge_into_ranges() {
        assert_eq!(match_ranges("println", &[0, 1, 2, 5, 9]), [0..3, 5..6]);
        assert_eq!(match_ranges("é!", &[1]), vec![0..2]);
    }

    #[test]
    fn spans_are_clipped_and_ordered() {
        let s = |a: usize, b: usize| Span {
            range: a..b,
            ..Span::default()
        };
        let list = [s(4, 9), s(0, 3), s(2, 5)];
        let got: Vec<_> = line_spans("abcdef", list.iter())
            .into_iter()
            .map(|(r, _)| r)
            .collect();
        assert_eq!(got, [0..3, 3..5, 5..6]);
    }

    #[test]
    fn prose_drops_markup_and_wraps() {
        assert_eq!(
            prose("See [docs](http://x) and `code` **now**"),
            "See docs and code now"
        );
        assert_eq!(prose("a [b c"), "a [b c");
        assert_eq!(wrap("one two three", 7), ["one two", "three"]);
        assert_eq!(wrap("abcdefghij", 4), ["abcd", "efgh", "ij"]);
        assert_eq!(wrap("", 4), [""]);
    }
}
