//! The code view's diagnostic card (iter-864's zed-editor hover card, Harper's hints and the LSP's): the pointer on an underlined range shows its mark and message by the word (below it, above when no room), the rest of the message under it and a foot with the keys and the source; it stays while the pointer crosses into it and goes 150 ms after it leaves, or at once on typing, a cursor move or a scroll. In a rendered note the card shows while the caret is on the range.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{
    AnyElement, Bounds, Context, Div, MouseMoveEvent, Pixels, Point, Task, anchored, canvas,
    deferred, div, point, prelude::*, px,
};

use super::decor::Diag;
use super::decor_plan::diag_boxes;
use super::hover::{Hover, Ptr, place};
use super::view::EditorView;
use crate::fonts;
use crate::theme::decor::{self as dc, Pal};
use crate::theme::{Theme, shadows, size as sz};

type Key = (i64, usize);

#[derive(Default)]
pub struct DiagHover {
    state: Hover<Key>,
    /// The grace's one-shot timer.
    timer: Option<Task<()>>,
    /// The card's box as last laid out (the pointer may move into it).
    card: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// What the card showed for: (topline, cursor line, mode); a change takes it away.
    at: (i64, i64, String),
}

impl EditorView {
    /// The underlined ranges on screen, in window px.
    fn diag_hits(&self) -> Vec<([f32; 4], Key)> {
        let Some((rows, view)) = self.vis_rows().filter(|_| self.native()) else {
            return Vec::new();
        };
        let o = self.origin.get();
        let (ox, oy) = (f32::from(o.x), f32::from(o.y));
        let boxes = diag_boxes(&self.notes.decor, view, &rows, self.cell_w, sz::EDIT_LINE());
        let to_window = |(r, k): ([f32; 4], Key)| ([r[0] + ox, r[1] + oy, r[2], r[3]], k);
        boxes.into_iter().map(to_window).collect()
    }

    fn diag_pointer(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let (x, y) = (f32::from(at.x), f32::from(at.y));
        let inside = |r: &[f32; 4]| x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3];
        let on = self.diag_hits().into_iter().find(|(r, _)| inside(r));
        let in_card = self.hover.card.get().is_some_and(|b| b.contains(&at));
        let p = match (on, in_card) {
            (Some((_, k)), _) => Ptr::On(k),
            (None, true) => Ptr::Card,
            (None, false) => Ptr::Off,
        };
        if self.hover.state.pointer(p, Instant::now()) {
            self.hover.at = self.diag_at();
            cx.notify();
        }
        let Some(due) = self.hover.state.due() else {
            return;
        };
        self.hover.timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(due - Instant::now()).await;
            let _ = this.update(cx, |v, cx| {
                if v.hover.state.tick(Instant::now()) {
                    cx.notify();
                }
            });
        }));
    }

    fn diag_at(&self) -> (i64, i64, String) {
        let v = self.vis_rows().map(|(_, v)| (v.topline, v.curline));
        let (top, cur) = v.unwrap_or_default();
        (top, cur, self.screen.mode.clone())
    }

    /// The page with the pointer followed for the card, and the card when one shows.
    pub(super) fn diag_layer(&mut self, page: Div, theme: &Theme, cx: &mut Context<Self>) -> Div {
        if self.hover.state.shown().is_some() && self.diag_at() != self.hover.at {
            self.hover.state.dismiss();
        }
        let page = page.on_mouse_move(cx.listener(|v, ev: &MouseMoveEvent, _, cx| {
            v.diag_pointer(ev.position, cx);
        }));
        let card = self.hover.state.shown().and_then(|k| {
            let g = self
                .notes
                .decor
                .diags
                .iter()
                .filter(|g| (g.lnum, g.col) == k);
            let g = g.min_by_key(|g| g.sev)?;
            let r = self.diag_hits().into_iter().find(|(_, j)| *j == k)?.0;
            Some(self.diag_card(g, r, theme))
        });
        if card.is_none() {
            self.hover.card.set(None);
        }
        page.children(card)
    }

    /// A rendered note's card: the diagnostic its caret is on, by the caret, at once.
    pub(super) fn note_card(&self, theme: &Theme) -> Option<AnyElement> {
        if self.screen.ext.cmdline.is_some() || self.notes.visual().is_some() {
            return None;
        }
        let at = (self.notes.line.0 as i64, self.notes.col - 1);
        let on = self.notes.decor.diags.iter().filter(|g| g.covers(at));
        let g = on.min_by_key(|g| g.sev)?;
        let r = self.caret.seen.rect.get()?;
        let r = [r.left(), r.top(), r.size.width, r.size.height].map(f32::from);
        Some(self.diag_card(g, r, theme))
    }

    fn diag_card(&self, g: &Diag, r: [f32; 4], theme: &Theme) -> AnyElement {
        let gap = 3.0;
        let floor =
            f32::from(self.origin.get().y) + self.screen.grid.height as f32 * sz::EDIT_LINE();
        let (below, y) = place(r[1], r[1] + r[3], card_height(g), gap, floor);
        let corner = if below {
            gpui::Corner::TopLeft
        } else {
            gpui::Corner::BottomLeft
        };
        let el = card(g, &Pal::of(theme), theme, self.hover.card.clone());
        let at = anchored().anchor(corner).position(point(px(r[0]), px(y)));
        deferred(at.snap_to_window().child(el))
            .with_priority(1)
            .into_any_element()
    }
}

/// The card's height, about (the side it goes on is picked before gpui lays it out).
fn card_height(g: &Diag) -> f32 {
    let (text, line) = dc::CARD_TEXT();
    let per_row = ((dc::CARD_W() - 30.0) / (text * 0.5)).max(1.0) as usize;
    let mut lines = g.msg.lines();
    let head = lines
        .next()
        .unwrap_or_default()
        .chars()
        .count()
        .div_ceil(per_row)
        .max(1);
    let rest = lines.filter(|l| !l.trim().is_empty()).take(8).count();
    (head + rest) as f32 * line + 16.0 + line + dc::CARD_PAD_X() + 3.0
}

/// The mark and the message's first line, the rest below, a foot with the keys and the source.
fn card(g: &Diag, pal: &Pal, theme: &Theme, rect: Rc<Cell<Option<Bounds<Pixels>>>>) -> AnyElement {
    let mut lines = g.msg.lines();
    let head = lines.next().unwrap_or_default().to_owned();
    let rest: Vec<String> = lines
        .filter(|l| !l.trim().is_empty())
        .take(8)
        .map(String::from)
        .collect();
    let src = [g.source.as_str(), g.code.as_str()];
    let src = src
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let (text, line) = dc::CARD_TEXT();
    let pad = dc::CARD_PAD_X();
    div()
        .relative()
        .w(px(dc::CARD_W()))
        .bg(pal.card)
        .rounded(px(dc::CARD_RADIUS()))
        .border_1()
        .border_color(pal.card_edge)
        .shadow(shadows(&[pal.card_shadow]))
        .overflow_hidden()
        .font_family(fonts::SANS)
        .text_size(px(text))
        .line_height(px(line))
        .text_color(theme.text_2)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.8))
                .pt(px(8.0))
                .px(px(pad))
                .pb(px(if rest.is_empty() { 8.0 } else { 0.0 }))
                .text_color(theme.text)
                .child(sev_mark(pal.sev(g.sev)))
                .child(div().child(head)),
        )
        .when(!rest.is_empty(), |d| {
            let body = div()
                .pt(px(2.4))
                .pb(px(8.0))
                .pl(px(21.6))
                .pr(px(pad))
                .flex()
                .flex_col();
            d.child(body.children(rest.into_iter().map(|l| div().child(l))))
        })
        .child(foot(src, pal, theme))
        .child(
            canvas(move |b, _, _| rect.set(Some(b)), |_, _, _, _| ())
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
        )
        .into_any_element()
}

/// The severity's round mark before the message.
fn sev_mark(colour: gpui::Hsla) -> gpui::Div {
    let m = dc::SEV_MARK();
    div()
        .flex_none()
        .size(px(m * 0.8))
        .mx(px(m * 0.1))
        .rounded(px(m * 0.4))
        .bg(colour)
}

/// The card's foot: the keys (`]d` next, `gra` quick fix) and the diagnostic's source.
fn foot(src: String, pal: &Pal, theme: &Theme) -> gpui::Div {
    let key = |k: &'static str, what: &'static str| {
        let k = div()
            .mr(px(3.2))
            .font_family(fonts::MONO)
            .text_color(theme.text_2)
            .child(k);
        div().flex().mr(px(9.6)).child(k).child(what)
    };
    div()
        .flex()
        .px(px(dc::CARD_PAD_X()))
        .pt(px(4.0))
        .pb(px(4.8))
        .border_t_1()
        .border_color(pal.card_edge)
        .text_size(px(dc::CARD_SMALL()))
        .text_color(theme.text_3)
        .child(key("]d", "next"))
        .child(key("gra", "quick fix"))
        .child(div().ml_auto().child(src))
}
