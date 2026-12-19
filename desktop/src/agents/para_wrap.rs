//! Wraps a paragraph's measured pieces (each in one font at one size) into rows, as iter-864's
//! `markdown::prose::wrap`: greedy, at blanks; a frag keeps a pen position per byte, so the
//! painter, the selection and the hit test map bytes and x.

use std::ops::Range;

/// A run of the text in one look: `xs[i]` is the pen before its byte `i` (inside a character,
/// that character's start), `xs[len]` the whole advance. `pad`: room kept before and after it
/// (an inline code's tint). `glue`: it never breaks inside.
#[derive(Clone, Debug)]
pub struct Piece {
    pub range: Range<usize>,
    pub xs: Vec<f32>,
    pub pad: (f32, f32),
    pub tag: usize,
    pub glue: bool,
}

/// A run of one piece's bytes on one row, its text from `x`; `xs` from there.
#[derive(Clone, Debug, PartialEq)]
pub struct Frag {
    pub range: Range<usize>,
    pub x: f32,
    pub xs: Vec<f32>,
    pub pad: (f32, f32),
    pub tag: usize,
}

impl Frag {
    pub fn x_of(&self, b: usize) -> f32 {
        self.x + self.xs[b.saturating_sub(self.range.start).min(self.xs.len() - 1)]
    }

    /// Its width without trailing blanks: what a tint or an underline covers.
    pub fn ink(&self, text: &str) -> f32 {
        let s = text[self.range.clone()].trim_end();
        self.x_of(self.range.start + s.len()) - self.x
    }
}

struct Ch {
    piece: usize,
    range: Range<usize>,
    w: f32,
    pad: (f32, f32),
    blank: bool,
    newline: bool,
}

impl Ch {
    fn full(&self) -> f32 {
        self.pad.0 + self.w + self.pad.1
    }
}

/// A row runs over past this much more than the width.
const SLACK: f32 = 0.5;

/// The rows of `pieces` (ranges of `text`, in order) in `width`. A word may run over several
/// pieces (`**bold**,`) and stays whole; blanks hang at their row's end; a word wider than the
/// row splits between characters; a newline ends its row. Always at least one row.
pub fn wrap(pieces: &[Piece], text: &str, width: f32) -> Vec<Vec<Frag>> {
    let chars = chars(pieces, text);
    let breaks = breaks(&chars, width + SLACK);
    let rows = breaks.windows(2);
    rows.map(|w| place(&chars[w[0]..w[1]], pieces)).collect()
}

fn chars(pieces: &[Piece], text: &str) -> Vec<Ch> {
    let mut out: Vec<Ch> = Vec::new();
    for (piece, p) in pieces.iter().enumerate() {
        let first = out.len();
        out.extend(text[p.range.clone()].char_indices().map(|(i, c)| {
            let e = i + c.len_utf8();
            // no-break spaces hold their words together
            let blank = c.is_whitespace() && !matches!(c, '\u{a0}' | '\u{2007}' | '\u{202f}');
            Ch {
                piece,
                range: p.range.start + i..p.range.start + e,
                w: p.xs[e] - p.xs[i],
                pad: (0.0, 0.0),
                blank: !p.glue && blank,
                newline: !p.glue && c == '\n',
            }
        }));
        if let Some(c) = out.get_mut(first) {
            c.pad.0 = p.pad.0;
        }
        if let Some(c) = out[first..].last_mut() {
            c.pad.1 = p.pad.1;
        }
    }
    out
}

/// Where each row starts, and the end.
fn breaks(chars: &[Ch], limit: f32) -> Vec<usize> {
    let mut out = vec![0];
    let (mut x, mut start, mut word) = (0.0, 0, None);
    for (i, c) in chars.iter().enumerate() {
        x += c.full();
        if !c.blank && x > limit && i > start {
            start = word.filter(|&b| b > start).unwrap_or(i);
            out.push(start);
            x = chars[start..=i].iter().map(Ch::full).sum();
            word = None;
        }
        let next = chars.get(i + 1);
        if c.blank && next.is_some_and(|n| !n.blank) {
            word = Some(i + 1);
        }
        if c.newline && next.is_some() {
            start = i + 1;
            out.push(start);
            (x, word) = (0.0, None);
        }
    }
    out.push(chars.len());
    out
}

/// One row's characters as frags, neighbours of one piece merged.
fn place(chars: &[Ch], pieces: &[Piece]) -> Vec<Frag> {
    let mut frags: Vec<Frag> = Vec::new();
    let mut x = 0.0;
    for c in chars {
        x += c.pad.0;
        let len = c.range.len();
        let tag = pieces[c.piece].tag;
        match frags.last_mut() {
            Some(f) if f.range.end == c.range.start && f.tag == tag => {
                let pen = f.xs[f.xs.len() - 1];
                f.range.end = c.range.end;
                f.xs.extend(std::iter::repeat_n(pen, len - 1));
                f.xs.push(pen + c.w);
                f.pad.1 = c.pad.1;
            }
            _ => {
                let mut xs = vec![0.0; len];
                xs.push(c.w);
                frags.push(Frag {
                    range: c.range.clone(),
                    x,
                    xs,
                    pad: c.pad,
                    tag,
                });
            }
        }
        x += c.w + c.pad.1;
    }
    frags
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texts at 10 px a character, padded and glued as told, wrapped at `width`.
    fn rows(texts: &[(&str, f32, bool)], width: f32) -> Vec<String> {
        let (text, pieces) = pieces(texts);
        let row = |r: &Vec<Frag>| r.iter().map(|f| &text[f.range.clone()]).collect();
        wrap(&pieces, &text, width).iter().map(row).collect()
    }

    fn pieces(texts: &[(&str, f32, bool)]) -> (String, Vec<Piece>) {
        let (mut text, mut out) = (String::new(), Vec::new());
        for (tag, &(t, pad, glue)) in texts.iter().enumerate() {
            let at = text.len();
            text.push_str(t);
            let pen = |b: usize| t[..t.floor_char_boundary(b)].chars().count() as f32 * 10.0;
            out.push(Piece {
                range: at..text.len(),
                xs: (0..=t.len()).map(pen).collect(),
                pad: (pad, pad),
                tag,
                glue,
            });
        }
        (text, out)
    }

    #[test]
    fn wraps_at_blanks_and_keeps_words_whole() {
        let plain = |t| [(t, 0.0, false)];
        assert_eq!(rows(&plain("aa bb cc dd"), 60.0), ["aa bb ", "cc dd"]);
        assert_eq!(rows(&plain("abcdefghij"), 40.0), ["abcd", "efgh", "ij"]);
        assert_eq!(rows(&plain("Best,\nTaylor"), 500.0), ["Best,\n", "Taylor"]);
        assert_eq!(rows(&plain("aa bb\u{a0}cc"), 60.0), ["aa ", "bb\u{a0}cc"]);
        assert_eq!(rows(&plain("ééé é"), 30.0), ["ééé ", "é"]);
        assert_eq!(rows(&[], 60.0), [""]);
        let bold = [
            ("xx ", 0.0, false),
            ("bold", 0.0, false),
            (", yy", 0.0, false),
        ];
        assert_eq!(rows(&bold, 70.0), ["xx ", "bold, ", "yy"]);
    }

    #[test]
    fn code_moves_whole_and_its_padding_takes_room() {
        let code = [("aaaa ", 0.0, false), ("bb cc", 0.0, true)];
        assert_eq!(rows(&code, 90.0), ["aaaa ", "bb cc"]);
        let (text, p) = pieces(&[("a ", 0.0, false), ("x = y", 3.5, true), (" b", 0.0, false)]);
        let row = &wrap(&p, &text, 500.0)[0];
        assert_eq!((row[1].x, row[1].pad), (23.5, (3.5, 3.5)));
        assert_eq!(row[2].x, 20.0 + 3.5 + 50.0 + 3.5);
    }
}
