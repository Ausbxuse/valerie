//! The PDF viewer drawn: the pages in sight on white paper with their marks (search hits, the
//! selection), and over them iter-864's reading aids: a jump's lit target, the ruler's dimmed
//! page, `f`'s labels and the peek strip at the bottom.

use gpui::{
    AnyElement, Div, FontWeight, Hsla, ObjectFit, Rgba, div, img, prelude::*, px, relative, white,
};

use super::pdf::{Pdf, turned_box};
use super::pdf_jump::{peek_h, peek_top, stack_rect};
use super::pdf_view::PdfView;
use crate::fonts;
use crate::theme::Theme;

// iter-864's reading aids, logical px (pdf/draw.rs).
const MARK_R: f32 = 2.0;
const LABEL_H: f32 = 13.0;
const LABEL_FONT: f32 = 10.0;
const TITLE_H: f32 = 18.0;
const RULER_DIM: f32 = 0.09;

fn rgba(r: f32, g: f32, b: f32, a: f32) -> Hsla {
    Rgba { r, g, b, a }.into()
}

impl PdfView {
    /// Everything the view draws.
    pub fn draw(&self, theme: &Theme) -> Vec<AnyElement> {
        let Some(p) = &self.pdf else {
            return Vec::new();
        };
        let mut out = self.pages_at(p, p.y, p.view().1, theme);
        out.extend(self.aids(p, theme));
        out.extend(self.peek_strip(p, theme));
        out
    }

    fn snap(&self, v: f32) -> f32 {
        (v * self.scale).round() / self.scale
    }

    /// The pages from stack px `y0` down `h`, each on white paper until its render arrives.
    fn pages_at(&self, p: &Pdf, y0: f32, h: f32, theme: &Theme) -> Vec<AnyElement> {
        let (left, width) = (self.snap(p.left()), self.snap(p.lay.width));
        let page = |i: usize| {
            let top = self.snap(p.lay.tops[i] - y0);
            let bottom = self.snap(p.lay.tops[i] + p.lay.heights[i] - y0);
            let paper = div().absolute().left(px(left)).top(px(top)).w(px(width));
            // recoloured pages wait for their render on the theme's ground, not white paper
            let ground = if super::recolor::on() {
                theme.bg
            } else {
                white()
            };
            let paper = paper.h(px(bottom - top)).bg(ground);
            match self.cache.get(i) {
                Some(im) => paper.child(img(im.clone()).size_full().object_fit(ObjectFit::Fill)),
                None => paper,
            }
            .children(marks(p, i, theme))
            .children(boxes(&self.sel_boxes(i), p, Theme::light().sel))
            .into_any_element()
        };
        p.lay.visible(y0, h, 0).map(page).collect()
    }

    /// The pages a peek shows, for the render plan.
    pub fn peek_pages(&self) -> Option<std::ops::Range<usize>> {
        let (p, pk, words) = (
            self.pdf.as_ref()?,
            self.jump.peek.as_ref()?,
            self.text.words.as_ref()?,
        );
        let y0 = peek_top(p, words.get(pk.target.page)?, pk)?;
        Some(p.lay.visible(y0, peek_h(p.view().1), 0))
    }

    /// A box in stack px drawn in the view from stack top `y0`, `pad` px larger.
    fn boxed(&self, p: &Pdf, r: [f32; 4], y0: f32, pad: f32, colour: Hsla) -> AnyElement {
        let x = p.left();
        let s = |v| px(self.snap(v));
        div()
            .absolute()
            .left(s(x + r[0] - pad))
            .top(s(r[1] - y0 - pad / 2.0))
            .w(s(r[2] - r[0] + 2.0 * pad))
            .h(s(r[3] - r[1] + pad))
            .rounded(px(MARK_R))
            .bg(colour)
            .into_any_element()
    }

    /// A box in points on page `pg` in stack px, when its words are read.
    fn at(&self, p: &Pdf, pg: usize, r: [f32; 4]) -> Option<[f32; 4]> {
        let words = self.text.words.as_ref()?;
        stack_rect(p, words.get(pg)?, pg, r)
    }

    fn aids(&self, p: &Pdf, theme: &Theme) -> Vec<AnyElement> {
        let mut out = Vec::new();
        if let Some((pg, r, _)) = self.jump.flash
            && let Some(r) = self.at(p, pg, r)
        {
            out.push(self.boxed(p, r, p.y, 2.0, theme.accent.opacity(0.30)));
        }
        out.extend(self.ruler_dim(p));
        for h in &self.jump.hints {
            let Some(rest) = h.label.strip_prefix(self.jump.typed.as_str()) else {
                continue;
            };
            let Some(r) = self.at(p, h.at.page, h.at.rect) else {
                continue;
            };
            out.push(self.boxed(p, r, p.y, 1.0, theme.accent.opacity(0.18)));
            out.push(self.hint_tag(p, r, rest));
        }
        out
    }

    /// A small dark tag over the reference's top left (below it at the view's top edge).
    fn hint_tag(&self, p: &Pdf, r: [f32; 4], rest: &str) -> AnyElement {
        let top = r[1] - p.y - 11.0;
        let top = if top < 1.0 { r[3] - p.y - 2.0 } else { top };
        let typed = div()
            .text_color(rgba(1.0, 1.0, 1.0, 0.4))
            .child(self.jump.typed.clone());
        let rest = div()
            .text_color(rgba(1.0, 0.86, 0.45, 1.0))
            .child(rest.to_string());
        div()
            .absolute()
            .left(px(self.snap(p.left() + r[0] - 4.0)))
            .top(px(self.snap(top)))
            .h(px(LABEL_H))
            .px(px(2.5))
            .flex()
            .items_center()
            .rounded(px(MARK_R))
            .bg(rgba(0.09, 0.09, 0.11, 0.86))
            .font_family(fonts::SANS)
            .text_size(px(LABEL_FONT))
            .font_weight(FontWeight::MEDIUM)
            .child(typed)
            .child(rest)
            .into_any_element()
    }

    /// The ruler's line clear, the rest of the pages' column a little dimmer.
    fn ruler_dim(&self, p: &Pdf) -> Vec<AnyElement> {
        let Some((pg, li)) = self.jump.ruler else {
            return Vec::new();
        };
        let words = self.text.words.as_ref();
        let line = words.and_then(|w| w.get(pg)?.lines.get(li)).map(|l| l.r);
        let Some(r) = line.and_then(|l| self.at(p, pg, l)) else {
            return Vec::new();
        };
        let (x, w, vh) = (p.left(), p.lay.width, p.view().1);
        let (t, b) = (self.snap(r[1] - p.y - 3.0), self.snap(r[3] - p.y + 3.0));
        let (l0, l1) = (self.snap(x + r[0] - 6.0), self.snap(x + r[2] + 6.0));
        let rect = |l: f32, t: f32, w: f32, h: f32| {
            let at = div().absolute().left(px(l)).top(px(t));
            let dim = rgba(0.0, 0.0, 0.0, RULER_DIM);
            at.w(px(w.max(0.0)))
                .h(px(h.max(0.0)))
                .bg(dim)
                .into_any_element()
        };
        vec![
            rect(x, 0.0, w, t),
            rect(x, b, w, vh - b),
            rect(x, t, l0 - x, b - t),
            rect(l1, t, x + w - l1, b - t),
        ]
    }

    /// The peek: the target's part of the stack in a strip at the bottom of the view.
    fn peek_strip(&self, p: &Pdf, theme: &Theme) -> Option<AnyElement> {
        let pk = self.jump.peek.as_ref()?;
        let pw = self.text.words.as_ref()?.get(pk.target.page)?;
        let (y0, h) = (peek_top(p, pw, pk)?, peek_h(p.view().1));
        let mut kids = self.pages_at(p, y0, h, theme);
        if let Some(r) = stack_rect(p, pw, pk.target.page, pk.target.rect) {
            kids.push(self.boxed(p, r, y0, 2.0, theme.accent.opacity(0.22)));
        }
        let title = format!("{} {} · p{}", pk.kind.name(), pk.num, pk.target.page + 1);
        let tag = div()
            .absolute()
            .top(px(6.0))
            .right(px(8.0))
            .h(px(TITLE_H))
            .px(px(6.0))
            .flex()
            .items_center()
            .gap(px(8.0))
            .rounded(px(6.0))
            .bg(theme.bg.opacity(0.9))
            .font_family(fonts::SANS)
            .text_size(px(crate::theme::size::CAPTION().0))
            .child(div().text_color(theme.text).child(title))
            .child(div().text_color(theme.text_3).child("⏎ jump  esc close"));
        kids.push(tag.into_any_element());
        let strip = div()
            .absolute()
            .left_0()
            .top(px(self.snap(p.view().1 - h)))
            .w(px(p.view().0))
            .h(px(h))
            .overflow_hidden()
            .bg(theme.bg)
            .border_t_1()
            .border_color(theme.accent.opacity(0.6))
            .shadow_lg()
            .children(kids);
        Some(strip.into_any_element())
    }
}

/// Boxes over a page's text (fractions of the unturned page) in `colour`.
fn boxes(bs: &[[f32; 4]], p: &Pdf, colour: Hsla) -> Vec<Div> {
    let mark = |b: &[f32; 4]| {
        let [l, t, r, bot] = turned_box(*b, p.rot);
        let at = div().absolute().left(relative(l)).top(relative(t));
        at.w(relative(r - l)).h(relative(bot - t)).bg(colour)
    };
    bs.iter().map(mark).collect()
}

/// The search's hits on page `i`, over the text: the one the view went to stronger.
fn marks(p: &Pdf, i: usize, theme: &Theme) -> Vec<Div> {
    let Some(s) = &p.search else {
        return Vec::new();
    };
    let on_page = s.hits.iter().enumerate().filter(|(_, h)| h.page == i);
    let hits = on_page.flat_map(|(n, h)| h.boxes.iter().map(move |b| (Some(n) == s.cur, *b)));
    let mark = |(cur, b): (bool, [f32; 4])| {
        let colour = theme.yellow.opacity(if cur { 0.55 } else { 0.3 });
        boxes(&[b], p, colour).remove(0)
    };
    hits.map(mark).collect()
}
