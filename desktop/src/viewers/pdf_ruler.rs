//! The PDF viewer's reading ruler (`gr`), as iter-864's: a text line kept clear while the rest
//! of the page dims a little; `j` / `k` move it by text line across pages, the view following.

use gpui::Context;

use super::keys::Cmd;
use super::pdf_jump::stack_rect;
use super::pdf_view::PdfView;
use super::words::PageWords;

/// The line `n` lines on (negative: back) from (page, line), across pages, clamped to the first
/// and last line.
pub fn step(pages: &[PageWords], from: (usize, usize), n: i32) -> (usize, usize) {
    let lines = |(pi, p): (usize, &PageWords)| (0..p.lines.len()).map(move |li| (pi, li));
    let flat: Vec<(usize, usize)> = pages.iter().enumerate().flat_map(lines).collect();
    let Some(last) = flat.len().checked_sub(1) else {
        return from;
    };
    let near = || flat.partition_point(|&x| x < from).min(last);
    let i = flat.iter().position(|&x| x == from).unwrap_or_else(near) as i64;
    flat[(i + i64::from(n)).clamp(0, last as i64) as usize]
}

/// The first line whose top is at or below `y` (points) in the leftmost column that has one
/// (reading order runs by column); the page's last line if none.
pub fn line_at(p: &PageWords, y: f32) -> Option<usize> {
    let last = p.lines.len().checked_sub(1)?;
    let mut best: Option<(f32, f32, usize)> = None;
    for (i, l) in p
        .lines
        .iter()
        .enumerate()
        .filter(|(_, l)| l.r[1] + 0.5 >= y)
    {
        let (x, top) = (l.r[0], l.r[1]);
        // the same column: about the same left edge
        let better =
            |(bx, bt, _): (f32, f32, usize)| x < bx - 40.0 || (x - bx).abs() <= 40.0 && top < bt;
        if best.is_none_or(better) {
            best = Some((x, top, i));
        }
    }
    Some(best.map_or(last, |b| b.2))
}

impl PdfView {
    /// `gr`: the ruler on the first line in view, or off.
    pub fn ruler_toggle(&mut self, cx: &mut Context<Self>) {
        if self.jump.ruler.take().is_some() {
            return;
        }
        let Some(words) = self.words_or_wait(Some(Cmd::Ruler), cx) else {
            return;
        };
        let Some(p) = &self.pdf else { return };
        let y = p.y + p.view().1 * 0.08;
        let pg = p.lay.page_at(y);
        let into = (y - p.lay.tops.get(pg).copied().unwrap_or(0.0)).max(0.0);
        let frac = into / p.lay.heights.get(pg).copied().unwrap_or(1.0).max(1.0);
        let first = |i: usize| {
            let pts = if i == pg { frac * words[i].h } else { 0.0 };
            line_at(&words[i], pts).map(|l| (i, l))
        };
        match (pg..words.len()).find_map(first) {
            Some(at) => self.jump.ruler = Some(at),
            None => self.note = Some("no text lines".into()),
        }
    }

    /// `j` / `k` with the ruler on: by text line; true when the ruler took the key.
    pub fn ruler_move(&mut self, n: i32) -> bool {
        let (Some(at), Some(words)) = (self.jump.ruler, self.text.words.clone()) else {
            return false;
        };
        let to = step(&words, at, n);
        self.jump.ruler = Some(to);
        let Some(p) = self.pdf.as_mut() else {
            return true;
        };
        let line = words
            .get(to.0)
            .and_then(|pw| Some((pw, pw.lines.get(to.1)?)));
        let Some(r) = line.and_then(|(pw, l)| stack_rect(p, pw, to.0, l.r)) else {
            return true;
        };
        let vh = p.view().1;
        if r[1] < p.y + vh * 0.1 || r[3] > p.y + vh * 0.8 {
            p.scroll_to(r[1] - vh * 0.35);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::select::tests::page;
    use super::*;

    #[test]
    fn steps_by_text_line() {
        let a = page(&[(100.0, &[(50.0, "a")]), (120.0, &[(50.0, "b")])]);
        let b = page(&[(100.0, &[(50.0, "c")])]);
        let pages = [a, b];
        assert_eq!(step(&pages, (0, 0), 1), (0, 1));
        assert_eq!(step(&pages, (0, 1), 1), (1, 0), "on to the next page");
        assert_eq!(step(&pages, (1, 0), -1), (0, 1));
        assert_eq!(step(&pages, (0, 0), -5), (0, 0), "clamped");
        assert_eq!(step(&pages, (1, 0), 9), (1, 0));
    }

    #[test]
    fn line_in_the_leftmost_column() {
        let two = page(&[
            (100.0, &[(50.0, "left")]),
            (200.0, &[(50.0, "left2")]),
            (90.0, &[(320.0, "right")]),
            (150.0, &[(320.0, "right2")]),
        ]);
        assert_eq!(line_at(&two, 0.0), Some(0));
        assert_eq!(line_at(&two, 120.0), Some(1));
        assert_eq!(
            line_at(&two, 250.0),
            Some(3),
            "nothing below: the last line"
        );
    }
}
