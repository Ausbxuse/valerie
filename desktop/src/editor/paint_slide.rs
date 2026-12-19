//! A scrolled window's rows drawn while they glide (scroll_glide.rs): each at its place between rows, cut to the window's cells, in the grid's glyphs.

use gpui::{App, Bounds, ContentMask, Pixels, Point, Window, point, px, size};

use super::cursor_motion::Motion;
use super::paint::{Glyph, glyphs, texts};
use super::redraw::Screen;
use super::scroll_glide::Region;
use crate::term::paint::grounds;
use crate::theme::{Theme, size as sz};

/// The gliding region's rows: (screen row, fractional; its glyphs from the region's left).
pub struct Shown {
    region: Region,
    rows: Vec<(f32, Vec<Option<Glyph>>)>,
}

impl Shown {
    /// The rows to draw this frame, while the motion's slide glides (`scale` px a pixel).
    pub fn of(s: &Screen, theme: &Theme, m: &Motion, scale: f32) -> Option<Shown> {
        let v = m.slide().view(sz::EDIT_LINE(), scale)?;
        let rows = v.rows.iter();
        let rows = rows.map(|(at, cells)| (*at, glyphs(s, theme, cells, None)));
        Some(Shown {
            region: v.region,
            rows: rows.collect(),
        })
    }

    /// Whether grid row `r` is the glide's to draw.
    pub fn covers(&self, r: usize) -> bool {
        (self.region.top..self.region.bot).contains(&r)
    }

    pub fn paint(&self, origin: Point<Pixels>, cw: f32, w: &mut Window, cx: &mut App) {
        let (lh, r) = (sz::EDIT_LINE(), self.region);
        let corner = origin + point(px(r.left as f32 * cw), px(r.top as f32 * lh));
        let (wide, high) = ((r.right - r.left) as f32 * cw, (r.bot - r.top) as f32 * lh);
        let bounds = Bounds::new(corner, size(px(wide), px(high)));
        w.with_content_mask(Some(ContentMask { bounds }), |w| {
            for (row, glyphs) in &self.rows {
                let at = origin + point(px(r.left as f32 * cw), px(row * lh));
                grounds(at, glyphs, |g| g.bg, (cw, lh), w);
                texts(at, glyphs, cw, w, cx);
            }
        });
    }
}
