//! The PDF viewer's stacked layout: pages top to bottom a gap apart, each as wide as the
//! reading column at the current zoom, plus the anchors that keep a page in place.

use std::ops::Range;

/// A page's rotation, clockwise, in quarter turns of 90°.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotation(pub u16);

impl Rotation {
    pub fn turned(self) -> Rotation {
        Rotation((self.0 + 90) % 360)
    }

    /// A page size as shown.
    pub fn size(self, (w, h): (f32, f32)) -> (f32, f32) {
        if self.0 % 180 == 90 { (h, w) } else { (w, h) }
    }
}

/// Where a relayout keeps the reader: a page and the fraction into it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub page: usize,
    pub fraction: f32,
}

/// Pages stacked in document coordinates.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub width: f32,
    pub tops: Vec<f32>,
    pub heights: Vec<f32>,
    pub total: f32,
}

impl Layout {
    /// `pages` in points; every page `base_w × zoom` wide, its height by its aspect.
    pub fn new(pages: &[(f32, f32)], base_w: f32, zoom: f32, rot: Rotation, gap: f32) -> Layout {
        let width = (base_w * zoom).max(1.0);
        let mut y = 0.0;
        let mut tops = Vec::with_capacity(pages.len());
        let mut heights = Vec::with_capacity(pages.len());
        for (i, &page) in pages.iter().enumerate() {
            let (pw, ph) = rot.size(page);
            let h = width * ph / pw.max(1.0);
            if i > 0 {
                y += gap;
            }
            tops.push(y);
            heights.push(h);
            y += h;
        }
        Layout {
            width,
            tops,
            heights,
            total: y,
        }
    }

    /// The page under document y, clamped; a gap belongs to the page above it.
    pub fn page_at(&self, y: f32) -> usize {
        let after = self.tops.partition_point(|&t| t <= y);
        after
            .saturating_sub(1)
            .min(self.tops.len().saturating_sub(1))
    }

    /// The pages meeting `[top, top + h)`, widened by `extra` on each side.
    pub fn visible(&self, top: f32, h: f32, extra: usize) -> Range<usize> {
        if self.tops.is_empty() {
            return 0..0;
        }
        let first = self.page_at(top);
        let last = self.page_at((top + h - 0.5).max(top));
        first.saturating_sub(extra)..(last + 1 + extra).min(self.tops.len())
    }

    pub fn anchor(&self, y: f32) -> Anchor {
        if self.tops.is_empty() {
            return Anchor::default();
        }
        let page = self.page_at(y);
        let fraction = ((y - self.tops[page]) / self.heights[page].max(1.0)).clamp(0.0, 1.0);
        Anchor { page, fraction }
    }

    pub fn at_anchor(&self, a: Anchor) -> f32 {
        match (self.tops.get(a.page), self.heights.get(a.page)) {
            (Some(t), Some(h)) => t + a.fraction * h,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Layout, Rotation};

    const PAGES: [(f32, f32); 3] = [(600.0, 800.0), (800.0, 600.0), (600.0, 800.0)];

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn pages_stack_a_gap_apart() {
        let g = Layout::new(&PAGES, 660.0, 1.0, Rotation(0), 8.0);
        assert!(
            near(g.tops[1], 888.0) && near(g.tops[2], 888.0 + 495.0 + 8.0),
            "{:?}",
            g.tops
        );
        assert!(near(g.total, 880.0 * 2.0 + 495.0 + 16.0));
        let l = Layout::new(&PAGES, 660.0, 1.0, Rotation(0), 0.0);
        let check = [
            (884.0, 0, &g),
            (888.0, 1, &g),
            (0.0, 0, &l),
            (879.9, 0, &l),
            (880.0, 1, &l),
        ];
        for (y, page, layout) in check {
            assert_eq!(layout.page_at(y), page, "y {y}");
        }
        assert_eq!(l.page_at(1e9), 2);
        assert_eq!(l.visible(800.0, 200.0, 0), 0..2);
        assert_eq!(l.visible(900.0, 100.0, 2), 0..3);
        assert_eq!(
            Layout::new(&[], 660.0, 1.0, Rotation(0), 0.0).visible(0.0, 100.0, 2),
            0..0
        );
    }

    #[test]
    fn zoom_rotation_and_anchors() {
        let l = Layout::new(&PAGES, 660.0, 1.0, Rotation(0), 0.0);
        let z = Layout::new(&PAGES, 660.0, 1.5, Rotation(0), 0.0);
        assert_eq!(z.width, 990.0);
        let r = Layout::new(&PAGES, 660.0, 1.0, Rotation(90), 0.0);
        assert!(near(r.heights[0], 495.0));
        let a = l.anchor(1000.0);
        assert_eq!(a.page, 1);
        let kept = z.anchor(z.at_anchor(a));
        assert_eq!(kept.page, 1);
        assert!((kept.fraction - a.fraction).abs() < 1e-4);
        assert_eq!(Rotation(270).turned(), Rotation(0));
    }
}
