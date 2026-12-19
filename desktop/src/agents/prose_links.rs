//! Bare URLs in a reply's text made links, as iter-864's autolink: a plain run's `http(s)://…` becomes a link span of its own, and an inline code span that is one URL is a link still drawn as code.
//!
//! API: `autolink(&mut [Block])`, `url_ranges(s)`.

use super::{Block, Span};
use std::ops::Range;

/// Every block's spans (table cells included) with their bare URLs linked.
pub fn autolink(blocks: &mut [Block]) {
    for b in blocks {
        match b {
            Block::Table { head, rows, .. } => {
                for cell in head.iter_mut().chain(rows.iter_mut().flatten()) {
                    link_spans(cell);
                }
            }
            b => {
                if let Some(spans) = super::spans_mut(b) {
                    link_spans(spans);
                }
            }
        }
    }
}

fn link_spans(spans: &mut Vec<Span>) {
    if !spans.iter().any(|s| s.text.contains("http")) {
        return;
    }
    let mut out = Vec::with_capacity(spans.len());
    for mut s in spans.drain(..) {
        let whole = |s: &Span| url_ranges(&s.text).first() == Some(&(0..s.text.len()));
        if s.style.link.is_some() || s.style.math || s.style.foot {
            out.push(s);
        } else if s.style.code {
            if whole(&s) {
                s.style.link = Some(s.text.clone());
            }
            out.push(s);
        } else {
            split(s, &mut out);
        }
    }
    *spans = out;
}

/// A plain span cut at its URLs, each URL a link span.
fn split(s: Span, out: &mut Vec<Span>) {
    let mut at = 0;
    let piece = |r: Range<usize>, link: bool| {
        let mut style = s.style.clone();
        style.link = link.then(|| s.text[r.clone()].to_string());
        Span {
            text: s.text[r].to_string(),
            style,
        }
    };
    for u in url_ranges(&s.text) {
        if u.start > at {
            out.push(piece(at..u.start, false));
        }
        out.push(piece(u.clone(), true));
        at = u.end;
    }
    if at < s.text.len() {
        out.push(piece(at..s.text.len(), false));
    }
}

/// The bare URLs in `s` (`http://`, `https://`), each without the punctuation that ends its
/// sentence (`.`, `,`, a `)` it did not open, …).
pub fn url_ranges(s: &str) -> Vec<Range<usize>> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(k) = ["https://", "http://"]
        .iter()
        .filter_map(|p| s[from..].find(p))
        .min()
    {
        let start = from + k;
        let ok_before = s[..start]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric());
        let end = s[start..]
            .find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '`'))
            .map_or(s.len(), |e| start + e);
        let end = start + trim_tail(&s[start..end]).len();
        let scheme = if s[start..].starts_with("https://") {
            8
        } else {
            7
        };
        if ok_before && end > start + scheme {
            out.push(start..end);
        }
        from = end.max(start + scheme);
    }
    out
}

/// `u` without the sentence punctuation and unopened closing brackets at its end.
fn trim_tail(mut u: &str) -> &str {
    while let Some(c) = u.chars().next_back() {
        let unbalanced = |open: char, close: char| {
            c == close && u.matches(open).count() < u.matches(close).count()
        };
        let punct = matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_');
        if punct || unbalanced('(', ')') || unbalanced('[', ']') || unbalanced('{', '}') {
            u = &u[..u.len() - c.len_utf8()];
        } else {
            break;
        }
    }
    u
}

#[cfg(test)]
mod tests {
    use super::super::{Block, blocks};
    use super::url_ranges;

    #[test]
    fn links_carry_their_urls() {
        let b = blocks(
            "See [the docs](https://a.b/c_(d)) and <https://x.y/z>, or https://e.f/g?h=1.\nAlso (https://p.q/r) and `https://h.io:8123/a.html`, not `cargo https`.",
        );
        let Block::Para(r) = &b[0] else {
            panic!("{b:?}")
        };
        let links: Vec<(&str, &str, bool)> = r
            .iter()
            .filter_map(|s| Some((s.text.as_str(), s.style.link.as_deref()?, s.style.code)))
            .collect();
        assert_eq!(
            links,
            [
                ("the docs", "https://a.b/c_(d)", false),
                ("https://x.y/z", "https://x.y/z", false),
                ("https://e.f/g?h=1", "https://e.f/g?h=1", false),
                ("https://p.q/r", "https://p.q/r", false),
                ("https://h.io:8123/a.html", "https://h.io:8123/a.html", true),
            ]
        );
        let text: String = r.iter().map(|s| s.text.as_str()).collect();
        assert!(text.ends_with("https://h.io:8123/a.html, not cargo https."));
    }

    #[test]
    fn bare_urls_leave_trailing_punctuation() {
        let s = "a https://x.org/a(b). b: http://y.io/p, c https://z.dev/q). nohttps://w.v";
        let got: Vec<&str> = url_ranges(s).into_iter().map(|r| &s[r]).collect();
        assert_eq!(
            got,
            ["https://x.org/a(b)", "http://y.io/p", "https://z.dev/q"]
        );
        assert!(url_ranges("https:// x").is_empty());
    }

    #[test]
    fn table_cells_link_too() {
        let b = blocks("| a | b |\n|---|---|\n| see http://h:1/x | 2 |");
        let Block::Table { rows, .. } = &b[0] else {
            panic!("{b:?}")
        };
        assert_eq!(rows[0][0][1].style.link.as_deref(), Some("http://h:1/x"));
    }
}
