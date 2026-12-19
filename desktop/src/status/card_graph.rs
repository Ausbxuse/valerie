//! The CPU card's graph (iter-864's `paint_card_graph`): the busy and the user part as soft
//! areas (purple for the system share showing above the blue user one, at 40 %), a hairline of
//! the load in blue on a 1 px floor, scaled to the peak (at least 50 %, in steps of 25).

use gpui::{Bounds, ContentMask, Hsla, PathBuilder, Pixels, Window, canvas, point, prelude::*, px};

use super::ring::stroke;

/// The graph filling its box (the caller sizes it).
pub fn graph(busy: Vec<u8>, sys: Vec<u8>, c: (Hsla, Hsla, Hsla)) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bx, _, window, _| paint(window, bx, &busy, &sys, c),
    )
    .size_full()
}

fn paint(window: &mut Window, bx: Bounds<Pixels>, busy: &[u8], sys: &[u8], c: (Hsla, Hsla, Hsla)) {
    let (x0, y0) = (f32::from(bx.origin.x), f32::from(bx.origin.y));
    let (w, h) = (f32::from(bx.size.width), f32::from(bx.size.height));
    let floor = y0 + h - 1.0;
    window.with_content_mask(Some(ContentMask { bounds: bx }), |window| {
        let base = Bounds::new(point(px(x0), px(floor)), gpui::size(px(w), px(1.0)));
        window.paint_quad(gpui::fill(base, c.2));
        if busy.len() < 2 {
            return;
        }
        let step = w / (busy.len() - 1) as f32;
        let peak = busy.iter().copied().max().unwrap_or(0).max(1) as f32;
        let top = ((peak / 25.0).ceil() * 25.0).clamp(50.0, 100.0);
        let lift = |v: f32| {
            if v > 0.0 {
                (v / top * (h - 1.0)).max(1.0)
            } else {
                0.0
            }
        };
        let at = |i: usize, v: f32| point(px(x0 + i as f32 * step), px(floor - lift(v)));
        let area = |v: &dyn Fn(usize) -> f32, col: Hsla, window: &mut Window| {
            let mut pts: Vec<_> = (0..busy.len()).map(|i| at(i, v(i))).collect();
            pts.push(point(px(x0 + w), px(floor)));
            pts.push(point(px(x0), px(floor)));
            let mut p = PathBuilder::fill();
            p.add_polygon(&pts, true);
            if let Ok(p) = p.build() {
                window.paint_path(p, col);
            }
        };
        let user = |i: usize| busy[i].saturating_sub(sys.get(i).copied().unwrap_or(0)) as f32;
        area(&|i| busy[i] as f32, c.1.opacity(0.4), window);
        area(&user, c.0.opacity(0.4), window);
        let line: Vec<_> = (0..busy.len()).map(|i| at(i, busy[i] as f32)).collect();
        stroke(window, &line, window.scale_factor().recip(), false, c.0);
    });
}
