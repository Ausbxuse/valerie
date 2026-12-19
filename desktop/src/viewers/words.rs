//! A PDF page's words and lines as pdfium reads them, in points of the page as shown (its crop
//! box and /Rotate applied), in its reading order: what selection, smart jump, the ruler and `ga`
//! work on.

use std::ops::Range;

use pdfium_render::prelude::*;

/// A word: a run between the spaces pdfium reads or generates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Word {
    /// `[left, top, right, bottom]`, points from the shown page's top left.
    pub r: [f32; 4],
    pub text: String,
}

/// A line: the words between two of pdfium's line breaks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub r: [f32; 4],
    pub words: Range<usize>,
}

/// One page's words and lines, and its size in points.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageWords {
    pub w: f32,
    pub h: f32,
    pub words: Vec<Word>,
    pub lines: Vec<Line>,
}

impl PageWords {
    /// The page's text, a line per line (`ga`).
    pub fn text(&self) -> String {
        let line = |l: &Line| {
            let ws = self.words[l.words.clone()].iter();
            ws.map(|w| w.text.as_str()).collect::<Vec<_>>().join(" ")
        };
        self.lines.iter().map(line).collect::<Vec<_>>().join("\n")
    }

    /// A box in points as fractions of the page, as the viewer draws marks.
    pub fn frac(&self, r: [f32; 4]) -> [f32; 4] {
        let (w, h) = (self.w.max(1.0), self.h.max(1.0));
        [r[0] / w, r[1] / h, r[2] / w, r[3] / h]
    }
}

/// Page space (PDF user units, y up) to the page as shown: pdfium maps three points
/// (`FPDF_PageToDevice`), which give the affine map.
struct Frame {
    m: [f32; 6],
}

impl Frame {
    fn of(page: &PdfPage) -> Result<Frame, String> {
        // sub-point precision from integer device coordinates
        const K: f32 = 64.0;
        let (w, h) = (page.width().value, page.height().value);
        let size = ((w * K).round() as Pixels, (h * K).round() as Pixels);
        let cfg = PdfRenderConfig::new().set_fixed_size(size.0, size.1);
        let at = |x: f32, y: f32| -> Result<(f32, f32), String> {
            let p = page.points_to_pixels(PdfPoints::new(x), PdfPoints::new(y), &cfg);
            let (dx, dy) = p.map_err(|e| format!("{e:?}"))?;
            Ok((dx as f32 / K, dy as f32 / K))
        };
        let (o, x1, y1) = (at(0.0, 0.0)?, at(1000.0, 0.0)?, at(0.0, 1000.0)?);
        let d = |a: f32, b: f32| (a - b) / 1000.0;
        let m = [
            d(x1.0, o.0),
            d(y1.0, o.0),
            o.0,
            d(x1.1, o.1),
            d(y1.1, o.1),
            o.1,
        ];
        Ok(Frame { m })
    }

    fn rect(&self, r: &PdfRect) -> [f32; 4] {
        let m = &self.m;
        let pt = |x: f32, y: f32| (m[0] * x + m[1] * y + m[2], m[3] * x + m[4] * y + m[5]);
        let a = pt(r.left().value, r.bottom().value);
        let b = pt(r.right().value, r.top().value);
        [a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)]
    }
}

const NONE: [f32; 4] = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];

fn union(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    [
        a[0].min(b[0]),
        a[1].min(b[1]),
        a[2].max(b[2]),
        a[3].max(b[3]),
    ]
}

/// `b` continues line `a` on its row (a sub- or superscript pdfium broke out): `a` runs across,
/// `b` is no taller and starts right of `a`'s start, and half the shorter height overlaps.
fn same_row(a: [f32; 4], b: [f32; 4]) -> bool {
    let (ha, hb) = (a[3] - a[1], b[3] - b[1]);
    let overlap = a[3].min(b[3]) - a[1].max(b[1]);
    a[2] - a[0] > ha && hb <= ha * 1.2 && b[0] > a[0] && overlap >= 0.5 * ha.min(hb)
}

/// Builds a page's words and lines from its characters.
#[derive(Default)]
struct Builder {
    pw: PageWords,
    cur: String,
    r: [f32; 4],
    line_from: usize,
}

impl Builder {
    fn end_word(&mut self) {
        if !self.cur.is_empty() && self.r[0] <= self.r[2] {
            let text = std::mem::take(&mut self.cur);
            self.pw.words.push(Word { r: self.r, text });
        }
        self.cur.clear();
        self.r = NONE;
    }

    fn end_line(&mut self) {
        self.end_word();
        let from = self.line_from;
        let pw = &mut self.pw;
        if let Some(first) = pw.words.get(from) {
            let r = pw.words[from..].iter().fold(first.r, |a, w| union(a, w.r));
            match pw.lines.last_mut() {
                Some(l) if l.words.end == from && same_row(l.r, r) => {
                    l.r = union(l.r, r);
                    l.words.end = pw.words.len();
                }
                _ => pw.lines.push(Line {
                    r,
                    words: from..pw.words.len(),
                }),
            }
        }
        self.line_from = self.pw.words.len();
    }

    fn push(&mut self, c: char, bounds: Option<[f32; 4]>) {
        if let Some(b) = bounds {
            self.r = union(self.r, b);
        }
        self.cur.push(c);
    }
}

/// A page's words and lines. pdfium marks a hyphen at a line's end as U+0002: it is a `-` here,
/// ending its line, so a selection joins the halves of the word again.
pub fn page_words(p: &PdfPage) -> Result<PageWords, String> {
    let f = Frame::of(p)?;
    let text = p.text().map_err(|e| format!("{e:?}"))?;
    let mut b = Builder {
        r: NONE,
        ..Builder::default()
    };
    (b.pw.w, b.pw.h) = (p.width().value, p.height().value);
    for ch in text.chars().iter() {
        let Some(c) = ch.unicode_char() else { continue };
        let bounds = || ch.loose_bounds().ok().map(|r| f.rect(&r));
        match c {
            '\r' | '\n' => b.end_line(),
            '\u{2}' => {
                b.push('-', bounds());
                b.end_line();
            }
            c if c.is_whitespace() => b.end_word(),
            c if c.is_control() => {}
            c => b.push(c, bounds()),
        }
    }
    b.end_line();
    Ok(b.pw)
}
