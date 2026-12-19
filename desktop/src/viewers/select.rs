//! Text selection on a PDF's pages, without I/O: the word under a point, a selection's text and
//! its boxes. A selection is two (page, word) ends, in reading order once sorted (a page's words
//! are in reading order, line by line).

use super::words::PageWords;

/// A selection end: (page, index into its `PageWords::words`).
pub type At = (usize, usize);

/// The ends of a selection in reading order.
pub fn ordered(a: At, b: At) -> (At, At) {
    if a <= b { (a, b) } else { (b, a) }
}

fn gap(v: f32, lo: f32, hi: f32) -> f32 {
    (lo - v).max(v - hi).max(0.0)
}

/// The word nearest the point (x, y) in page points: on the nearest line (by box distance, so a
/// point beside a column picks that column's line), the nearest word along it.
pub fn word_at(pw: &PageWords, x: f32, y: f32) -> Option<usize> {
    let d = |r: [f32; 4]| gap(x, r[0], r[2]) + gap(y, r[1], r[3]);
    let lines = pw.lines.iter().filter(|l| !l.words.is_empty());
    let line = lines.min_by(|a, b| d(a.r).total_cmp(&d(b.r)))?;
    let along = |i: usize| gap(x, pw.words[i].r[0], pw.words[i].r[2]);
    line.words
        .clone()
        .min_by(|&a, &b| along(a).total_cmp(&along(b)))
}

/// The first and last word of the line holding word `w` (a triple click).
pub fn line_ends(pw: &PageWords, w: usize) -> Option<(usize, usize)> {
    let l = pw.lines.iter().find(|l| l.words.contains(&w))?;
    Some((l.words.start, l.words.end - 1))
}

/// The words of each line of `page` inside the selection [a, b] (both ends included).
fn runs(
    pw: &PageWords,
    page: usize,
    a: At,
    b: At,
) -> impl Iterator<Item = std::ops::Range<usize>> + '_ {
    let (a, b) = ordered(a, b);
    let lo = if page == a.0 { a.1 } else { 0 };
    let hi = if page == b.0 { b.1 + 1 } else { usize::MAX };
    let inside = page >= a.0 && page <= b.0;
    let lines = pw.lines.iter().filter(move |_| inside);
    lines
        .map(move |l| l.words.start.max(lo)..l.words.end.min(hi))
        .filter(|r| !r.is_empty())
}

/// The selection's text: words joined by spaces, lines by newlines; a word broken by a hyphen at
/// a line's end joins up again.
pub fn text(pages: &[PageWords], a: At, b: At) -> String {
    let (a, b) = ordered(a, b);
    let mut out = String::new();
    for (pg, pw) in pages.iter().enumerate().take(b.0 + 1).skip(a.0) {
        for r in runs(pw, pg, a, b) {
            let words = pw.words[r].iter().map(|w| w.text.as_str());
            let line = words.collect::<Vec<_>>().join(" ");
            if !out.is_empty() {
                let before = out[..out.len() - 1].chars().last();
                if out.ends_with('-') && before.is_some_and(char::is_alphabetic) {
                    out.pop();
                } else {
                    out.push('\n');
                }
            }
            out.push_str(&line);
        }
    }
    out
}

/// The selection's boxes on `page` in points: one per line run, from its first word's left to
/// its last word's right, the line's height.
pub fn rects(pw: &PageWords, page: usize, a: At, b: At) -> Vec<[f32; 4]> {
    let boxed = |r: std::ops::Range<usize>| {
        let l = pw.lines.iter().find(|l| l.words.contains(&r.start))?;
        let (first, last) = (&pw.words[r.start], &pw.words[r.end - 1]);
        Some([first.r[0], l.r[1], last.r[2], l.r[3]])
    };
    runs(pw, page, a, b).filter_map(boxed).collect()
}

#[cfg(test)]
#[path = "select_tests.rs"]
pub mod tests;
