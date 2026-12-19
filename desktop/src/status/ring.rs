//! The corner's drawn shapes (iter-864's rings.rs and marks): the usage/context ring (a thin
//! week ring around a thick one, arcs from the top clockwise, round ends), the agents' marks
//! (the working ring, the asking `!` disc), the CPU load graph and the battery lying.

use gpui::{
    Bounds, Div, Hsla, PathBuilder, Pixels, Point, Window, canvas, div, point, prelude::*, px,
};

use crate::theme::size;

pub(crate) fn stroke(
    window: &mut Window,
    pts: &[Point<Pixels>],
    width: f32,
    closed: bool,
    colour: Hsla,
) {
    let mut p = PathBuilder::stroke(px(width));
    p.add_polygon(pts, closed);
    if let Ok(p) = p.build() {
        window.paint_path(p, colour);
    }
}

pub(crate) fn disc(window: &mut Window, c: Point<Pixels>, r: f32, colour: Hsla) {
    let pts: Vec<_> = (0..16)
        .map(|i| {
            let t = i as f32 / 16.0 * std::f32::consts::TAU;
            point(c.x + px(r * t.cos()), c.y + px(r * t.sin()))
        })
        .collect();
    let mut p = PathBuilder::fill();
    p.add_polygon(&pts, true);
    if let Ok(p) = p.build() {
        window.paint_path(p, colour);
    }
}

/// An arc from the top clockwise to `frac`; round ends when `caps` (a dot at 0).
pub(crate) fn arc(
    w: &mut Window,
    c: Point<Pixels>,
    r: f32,
    width: f32,
    frac: f32,
    col: Hsla,
    caps: bool,
) {
    arc_at(w, c, (r, width), (0.0, frac), col, caps);
}

/// An arc of `frac` of a turn starting `from` (turns, clockwise from the top), `rw` its radius
/// and width.
fn arc_at(
    w: &mut Window,
    c: Point<Pixels>,
    (r, width): (f32, f32),
    (from, frac): (f32, f32),
    col: Hsla,
    caps: bool,
) {
    let frac = frac.clamp(0.0, 1.0);
    let start = (from - 0.25) * std::f32::consts::TAU;
    let end = start + frac * std::f32::consts::TAU;
    let at = |a: f32| point(c.x + px(r * a.cos()), c.y + px(r * a.sin()));
    if frac > 0.0 {
        let n = ((frac * 64.0).ceil() as usize).max(2);
        let pts: Vec<_> = (0..=n)
            .map(|i| at(start + (end - start) * i as f32 / n as f32))
            .collect();
        stroke(w, &pts, width, frac >= 1.0, col);
    }
    if caps && frac < 1.0 {
        for a in [start, end] {
            disc(w, at(a), width / 2.0, col);
        }
    }
}

fn boxed(d: f32, paint: impl Fn(Bounds<Pixels>, &mut Window) + 'static) -> Div {
    div()
        .flex_none()
        .size(px(d))
        .child(canvas(|_, _, _| {}, move |b, _, w, _| paint(b, w)).size_full())
}

/// The ring: `week` a thin outer arc in `dim`, `frac` the thick inner one in `col`.
pub fn ring(frac: f32, col: Hsla, week: f32, dim: Hsla, track: Hsla) -> Div {
    boxed(size::RING_D(), move |b, w| {
        let c = b.center();
        let (ro, wo) = (size::RING_OUT_R(), size::RING_OUT_W());
        arc(w, c, ro, wo, 1.0, track, false);
        if week > 0.0 {
            arc(w, c, ro, wo, week, dim, false);
        }
        arc(w, c, size::RING_R(), size::RING_W(), 1.0, track, false);
        arc(w, c, size::RING_R(), size::RING_W(), frac, col, true);
    })
}

/// The corner's working mark, still (iter-864's status corner drew `Mark::Work` at turn 0): the
/// faint circle and its quarter at the top; nothing turns, so the corner asks for no frames.
pub fn work_still(col: Hsla) -> Div {
    boxed(size::ST_MARK(), move |b, w| {
        let k = f32::from(b.size.width) / 16.0;
        let c = b.center();
        arc(w, c, 6.0 * k, 2.0 * k, 1.0, col.opacity(0.25), false);
        arc_at(w, c, (6.0 * k, 2.0 * k), (0.0, 0.25), col, true);
    })
}

/// The finished mark: iter-864's tick (`mk-done`, a 2-wide stroke in its 16 box, round ends), no
/// circle round it.
pub fn done(col: Hsla) -> Div {
    boxed(size::ST_MARK(), move |b, w| {
        let k = f32::from(b.size.width) / 16.0;
        let o = b.origin;
        let at = |x: f32, y: f32| point(o.x + px(x * k), o.y + px(y * k));
        stroke(
            w,
            &[at(3.2, 8.4), at(6.2, 11.4), at(12.8, 4.6)],
            2.0 * k,
            false,
            col,
        );
        for (x, y) in [(3.2, 8.4), (6.2, 11.4), (12.8, 4.6)] {
            disc(w, at(x, y), k, col);
        }
    })
}

/// The asking mark: a tinted disc, its rim, and a `!`.
pub fn need(col: Hsla) -> Div {
    boxed(size::ST_MARK(), move |b, w| {
        let k = f32::from(b.size.width) / 16.0;
        let c = b.center();
        disc(w, c, 7.0 * k, col.opacity(0.2));
        arc(w, c, 6.4 * k, 1.2 * k, 1.0, col.opacity(0.55), false);
        let bar = [point(c.x, c.y - px(3.4 * k)), point(c.x, c.y + px(0.6 * k))];
        stroke(w, &bar, 1.7 * k, false, col);
        disc(w, point(c.x, c.y + px(3.2 * k)), k, col);
    })
}

/// The CPU graph: the loads oldest first, right-aligned; the top the peak, at least 50 %; a
/// hairline baseline in `track`, the area at 25 % of `col` under a line in `col`.
pub fn graph(busy: Vec<u8>, col: Hsla, track: Hsla) -> Div {
    boxed(0.0, move |b, w| paint_graph(w, b, &busy, col, track))
        .w(px(size::GRAPH_W()))
        .h(px(size::GRAPH_H()))
}

fn paint_graph(window: &mut Window, bx: Bounds<Pixels>, busy: &[u8], col: Hsla, track: Hsla) {
    let (x0, y0) = (f32::from(bx.origin.x), f32::from(bx.origin.y));
    let (w, h) = (f32::from(bx.size.width), f32::from(bx.size.height));
    let base = y0 + h - 0.4;
    let hair = Bounds::new(point(px(x0), px(y0 + h - 0.8)), gpui::size(px(w), px(0.8)));
    window.paint_quad(gpui::fill(hair, track));
    if busy.len() < 2 {
        return;
    }
    let step = w / (size::SPARK_N - 1) as f32;
    let top = busy.iter().copied().max().unwrap_or(0).max(50) as f32;
    let left = x0 + w - (busy.len() - 1) as f32 * step;
    let y = |v: u8| px(base - v as f32 / top * (h - 1.0));
    let line: Vec<_> = busy
        .iter()
        .enumerate()
        .map(|(i, v)| point(px(left + i as f32 * step), y(*v)))
        .collect();
    let mut area = line.clone();
    area.push(point(px(x0 + w), px(base)));
    area.push(point(px(left), px(base)));
    let mut p = PathBuilder::fill();
    p.add_polygon(&area, true);
    if let Ok(p) = p.build() {
        window.paint_path(p, col.opacity(0.25));
    }
    stroke(window, &line, 1.0, false, col);
}

/// The battery lying: a 1 px outline in `line`, the nub right, the level filling from the left.
pub fn battery(frac: f32, line: Hsla, fill: Hsla) -> Div {
    let (w, h) = (size::BAT_W(), size::BAT_H());
    let top = (size::RING_D() - h) / 2.0;
    let inset = 1.5;
    let level = (w - 2.0 * inset) * frac.clamp(0.0, 1.0);
    let body = div()
        .absolute()
        .left_0()
        .top(px(top))
        .w(px(w))
        .h(px(h))
        .rounded(px(size::dp(2.5)))
        .border(px(1.0))
        .border_color(line);
    let nub = div()
        .absolute()
        .left(px(w + 0.5))
        .top(px((size::RING_D() - size::BAT_NUB_H()) / 2.0))
        .w(px(size::BAT_NUB_W()))
        .h(px(size::BAT_NUB_H()))
        .rounded_r(px(size::BAT_NUB_W() / 2.0))
        .bg(line);
    let fill = div()
        .absolute()
        .left(px(inset))
        .top(px(top + inset))
        .w(px(level))
        .h(px(h - 2.0 * inset))
        .rounded(px(size::dp(1.0)))
        .bg(fill);
    div()
        .relative()
        .flex_none()
        .w(px(w + 0.5 + size::BAT_NUB_W()))
        .h(px(size::RING_D()))
        .child(body)
        .child(nub)
        .when(level > 0.0, |d| d.child(fill))
}
