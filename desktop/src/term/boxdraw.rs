//! Box drawing and block elements drawn as shapes over whole cells (iter-864's core boxdraw, as in kitty and ghostty), so lines join across cells and rows whatever the font's glyphs: the text keeps a space in each box character's cell and the shapes (boxshapes.rs) are painted over it, each edge snapped to device pixels.

use gpui::{Bounds, Hsla, Path, Window, fill, point, px, size};

pub use super::boxshapes::Prim;
use super::boxshapes::prims;

pub fn is_box(c: char) -> bool {
    ('\u{2500}'..='\u{259F}').contains(&c)
}

/// A shape snapped to device pixels, in window coordinates.
#[derive(Clone, Debug, PartialEq)]
pub enum Placed {
    Rect {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        alpha: f32,
    },
    Quad([(f32, f32); 4]),
}

fn snap(v: f32, scale: f32) -> f32 {
    (v * scale).round() / scale
}

/// The shapes of `c` in the `cw` x `lh` cell at (`x`, `y`), each rectangle's edges
/// snapped to device pixels on their own so neighbouring cells share them.
pub fn place(c: char, x: f32, y: f32, cw: f32, lh: f32, scale: f32) -> Vec<Placed> {
    let Some(prims) = prims(c, cw, lh, 1.0 / scale) else {
        return Vec::new();
    };
    prims
        .into_iter()
        .map(|p| match p {
            Prim::Rect {
                x: rx,
                y: ry,
                w,
                h,
                alpha,
            } => {
                let (l, r) = (snap(x + rx, scale), snap(x + rx + w, scale));
                let (t, b) = (snap(y + ry, scale), snap(y + ry + h, scale));
                let (r, b) = (r.max(l + 1.0 / scale), b.max(t + 1.0 / scale));
                Placed::Rect {
                    x: l,
                    y: t,
                    w: r - l,
                    h: b - t,
                    alpha,
                }
            }
            Prim::Quad(q) => Placed::Quad(q.map(|(qx, qy)| (x + qx, y + qy))),
        })
        .collect()
}

/// Paints `c` over the `cw` x `lh` cell at (`x`, `y`) in `color`.
pub fn paint(c: char, x: f32, y: f32, cw: f32, lh: f32, color: Hsla, window: &mut Window) {
    for p in place(c, x, y, cw, lh, window.scale_factor()) {
        match p {
            Placed::Rect { x, y, w, h, alpha } => {
                let mut col = color;
                col.a *= alpha;
                window.paint_quad(fill(
                    Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
                    col,
                ));
            }
            Placed::Quad(q) => {
                let p = |i: usize| point(px(q[i].0), px(q[i].1));
                let mut path = Path::new(p(0));
                path.line_to(p(1));
                path.line_to(p(2));
                path.line_to(p(3));
                path.line_to(p(0));
                window.paint_path(path, color);
            }
        }
    }
}

#[cfg(test)]
#[path = "boxdraw_tests.rs"]
mod tests;
