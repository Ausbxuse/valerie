//! The chooser that flashes while a views key is held (iter-864 views_pop): "Views 1 2 3 4" with
//! the asked-for count ringed, then this count's arrangements as small glyphs. Pure spec, then
//! the sheet; it never takes the keys, so the next views key still reaches the window.

use gpui::{Context, Div, Hsla, Window, div, prelude::*, px};

use super::model::{MAX, Views, arrangements};
use crate::fonts;
use crate::picker::sheet::surface;
use crate::theme::{Theme, size};

/// What the chooser shows: each count (on, too many for the width), the arrangements (name,
/// slots, on), and how many show when the window is too narrow for the count asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Spec {
    pub counts: [(u8, bool, bool); MAX as usize],
    pub asked: u8,
    pub arrs: Vec<(&'static str, &'static [[f32; 4]], bool)>,
    pub auto: Option<u8>,
}

/// The chooser for `v`; `cap` is how many the width holds, `shown` how many show.
pub fn spec(v: &Views, cap: u8, shown: u8) -> Spec {
    let n = v.count();
    let cur = v.arrangement(n);
    let arrs = arrangements(n).iter().enumerate();
    Spec {
        counts: [1, 2, 3, 4].map(|k| (k, k == n, k > cap)),
        asked: n,
        arrs: arrs.map(|(i, a)| (a.name, a.rects, i == cur)).collect(),
        auto: (cap < n && shown < n).then_some(shown),
    }
}

pub struct Chooser {
    pub spec: Spec,
}

impl Render for Chooser {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let s = &self.spec;
        let counts = s.counts.iter().map(|&(k, on, dim)| {
            chip(on, &t)
                .px(px(size::VIEWS_CHIP_X()))
                .py(px(size::VIEWS_CHIP_Y()))
                .min_w(px(size::VIEWS_CHIP_W()))
                .justify_center()
                .text_size(px(size::H3().0))
                .when(dim, |d| d.opacity(0.35))
                .child(k.to_string())
        });
        let arrs = s.arrs.iter().map(|&(name, rects, on)| {
            chip(on, &t)
                .flex_col()
                .items_center()
                .px(px(size::VIEWS_GAP()))
                .pt(px(6.0))
                .pb(px(4.0))
                .text_size(px(size::CAPTION().0))
                .child(glyph(rects, if on { t.text } else { t.text_3 }))
                .child(name)
        });
        let row = || div().flex().gap(px(size::VIEWS_GAP()));
        let note = s.auto.map(|n| {
            let words = format!("window is narrow: showing {n} (auto)");
            div()
                .mt(px(10.0))
                .text_size(px(size::SMALL().0))
                .child(words)
        });
        let body = surface(&t)
            .px(px(size::VIEWS_PAD_X()))
            .py(px(size::VIEWS_PAD_Y()))
            .min_w(px(size::VIEWS_MIN_W()))
            .font_family(fonts::SANS)
            .child(head("Views", "Alt-[  Alt-]", &t))
            .child(row().mb(px(12.0)).children(counts))
            .child(head(&format!("Arrangement for {}", s.asked), "Alt-\\", &t))
            .child(row().children(arrs))
            .children(note.map(|d| d.text_color(t.text_3)));
        div()
            .id("views-chooser")
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
    }
}

/// A section's heading: its name in capitals, its keys at the right.
fn head(left: &str, right: &str, t: &Theme) -> Div {
    div()
        .flex()
        .justify_between()
        .mb(px(size::VIEWS_GAP()))
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_3)
        .font_family(fonts::MONO)
        .child(left.to_uppercase())
        .child(right.to_string())
}

/// A count or arrangement button: the chosen one ringed and darker.
fn chip(on: bool, t: &Theme) -> Div {
    div()
        .flex()
        .rounded(px(size::VIEWS_CHIP_R()))
        .bg(t.text.opacity(if on { 0.11 } else { 0.06 }))
        .text_color(if on { t.text } else { t.text_3 })
        .when(on, |d| d.border_1().border_color(t.text))
}

/// An arrangement's slots, a hairline apart, in a small box.
fn glyph(rects: &[[f32; 4]], ink: Hsla) -> Div {
    let (w, h) = size::VIEWS_GLYPH();
    let e = 1.0;
    let side = |f: f32, len: f32, lo: bool| {
        let inner = f > 0.0 && f < 1.0;
        f * len
            + if !inner {
                0.0
            } else if lo {
                e
            } else {
                -e
            }
    };
    let slots = rects.iter().map(|r| {
        let (x0, y0) = (side(r[0], w, true), side(r[1], h, true));
        let (x1, y1) = (side(r[2], w, false), side(r[3], h, false));
        div()
            .absolute()
            .left(px(x0))
            .top(px(y0))
            .w(px(x1 - x0))
            .h(px(y1 - y0))
            .rounded(px(size::VIEWS_GLYPH_R()))
            .bg(ink)
    });
    div()
        .relative()
        .w(px(w))
        .h(px(h))
        .mb(px(4.0))
        .children(slots)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::model::Op;

    #[test]
    fn the_chooser_marks_the_asked_count_and_arrangement() {
        let mut v = Views::default();
        v.apply(Op::Set(3));
        v.apply(Op::Next);
        let s = spec(&v, 4, 3);
        assert_eq!(s.counts.map(|c| c.1), [false, false, true, false]);
        assert!(s.counts.iter().all(|c| !c.2));
        assert_eq!(s.arrs.iter().position(|a| a.2), Some(1));
        assert_eq!(s.arrs[1].0, "Big left, two right");
        assert_eq!(s.auto, None);
    }

    #[test]
    fn a_narrow_window_dims_what_it_cannot_hold_and_says_auto() {
        let mut v = Views::default();
        v.apply(Op::Set(4));
        let s = spec(&v, 2, 2);
        assert_eq!(s.counts.map(|c| c.2), [false, false, true, true]);
        assert_eq!(s.auto, Some(2));
        assert_eq!(spec(&v, 4, 2).auto, None, "fewer columns is not narrow");
    }
}
