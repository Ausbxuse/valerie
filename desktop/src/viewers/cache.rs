//! The PDF viewer's render cache: which pages to render next (those in sight ±2, nearest first,
//! two at a time), which far pages to let go, and which renders to keep. No I/O: the view runs
//! the renders on pdfium's thread and reports back.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use super::layout::Rotation;

/// Renders asked for at once: pdfium renders one page at a time, so one runs and one waits,
/// and a scroll's newer pages queue behind at most one stale one.
pub const MAX_JOBS: usize = 2;
/// Widest page render, device px; zoomed further, pages are upscaled.
const MAX_WIDTH: u32 = 3000;
/// Rendered pages kept beyond those near the view.
const KEEP_AROUND: usize = 4;

/// What a render was made for; a page is current when its key matches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderKey {
    /// Bumped when the file changes.
    pub epoch: u64,
    pub width: u32,
    pub rotation: Rotation,
    /// The noir recolour's ground and text (`[b, g, r]`), when on.
    pub recolor: Option<([u8; 3], [u8; 3])>,
}

impl RenderKey {
    /// The key of pages `logical_w` wide at device `scale`.
    pub fn new(epoch: u64, logical_w: f32, scale: f32, rotation: Rotation) -> Self {
        let width = (logical_w * scale).round().max(0.0) as u32;
        RenderKey {
            epoch,
            width: width.clamp(16, MAX_WIDTH),
            rotation,
            recolor: None,
        }
    }

    /// The same key for a render recoloured to these colours.
    pub fn recoloured(self, recolor: Option<([u8; 3], [u8; 3])>) -> Self {
        RenderKey { recolor, ..self }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Output<T> {
    Render {
        page: usize,
        key: RenderKey,
    },
    /// An image the GPU atlas should let go of.
    Release(T),
}

#[derive(Debug)]
pub struct RenderCache<T> {
    pages: HashMap<usize, (RenderKey, T)>,
    inflight: HashSet<usize>,
}

impl<T> Default for RenderCache<T> {
    fn default() -> Self {
        RenderCache {
            pages: HashMap::new(),
            inflight: HashSet::new(),
        }
    }
}

impl<T> RenderCache<T> {
    /// The page's latest render, current or not: an older one still beats a blank page.
    pub fn get(&self, page: usize) -> Option<&T> {
        self.pages.get(&page).map(|(_, img)| img)
    }

    /// Lets far pages go and asks for the renders the pages in `visible` lack, nearest to
    /// `focus` first.
    pub fn plan(&mut self, key: RenderKey, visible: Range<usize>, focus: usize) -> Vec<Output<T>> {
        let mut out = self.evict(&visible);
        let mut order: Vec<usize> = visible.collect();
        order.sort_by_key(|&i| i.abs_diff(focus));
        for page in order {
            if self.inflight.len() >= MAX_JOBS {
                break;
            }
            let current = self.pages.get(&page).is_some_and(|(k, _)| *k == key);
            if current || !self.inflight.insert(page) {
                continue;
            }
            out.push(Output::Render { page, key });
        }
        out
    }

    /// A render came back; it replaces the page's image unless a current one is there.
    pub fn rendered(
        &mut self,
        page: usize,
        key: RenderKey,
        img: T,
        current: RenderKey,
    ) -> Vec<Output<T>> {
        self.inflight.remove(&page);
        let newer = self.pages.get(&page).is_some_and(|(k, _)| *k == current);
        if newer && key != current {
            return vec![Output::Release(img)];
        }
        match self.pages.insert(page, (key, img)) {
            Some((_, old)) => vec![Output::Release(old)],
            None => Vec::new(),
        }
    }

    /// A render failed; the page may be asked for again.
    pub fn failed(&mut self, page: usize) {
        self.inflight.remove(&page);
    }

    fn evict(&mut self, visible: &Range<usize>) -> Vec<Output<T>> {
        let keep = visible.start.saturating_sub(KEEP_AROUND)..visible.end + KEEP_AROUND;
        let far: Vec<usize> = self
            .pages
            .keys()
            .copied()
            .filter(|i| !keep.contains(i))
            .collect();
        far.into_iter()
            .filter_map(|i| self.pages.remove(&i))
            .map(|(_, img)| Output::Release(img))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::{Output, RenderCache, RenderKey};
    use crate::viewers::layout::Rotation;

    fn key(epoch: u64, width: u32) -> RenderKey {
        RenderKey {
            epoch,
            width,
            rotation: Rotation(0),
            recolor: None,
        }
    }

    /// Outputs as short strings: `r3` render page 3, `x3` let image 3 go.
    fn show(out: Vec<Output<usize>>) -> Vec<String> {
        let one = |o: Output<usize>| match o {
            Output::Render { page, .. } => format!("r{page}"),
            Output::Release(img) => format!("x{img}"),
        };
        out.into_iter().map(one).collect()
    }

    #[test]
    fn renders_nearest_first_two_at_a_time() {
        let mut c = RenderCache::default();
        let k = key(1, 800);
        assert_eq!(show(c.plan(k, 0..5, 2)), ["r2", "r1"]);
        assert!(show(c.plan(k, 0..5, 2)).is_empty(), "both still running");
        assert!(show(c.rendered(2, k, 2, k)).is_empty());
        assert_eq!(show(c.plan(k, 0..5, 2)), ["r3"]);
        c.failed(1);
        assert_eq!(
            show(c.plan(k, 0..5, 2)),
            ["r1"],
            "a failed page is asked again"
        );
    }

    #[test]
    fn far_pages_are_let_go() {
        let mut c = RenderCache::default();
        let k = key(1, 800);
        c.plan(k, 0..2, 0);
        c.rendered(0, k, 100, k);
        c.rendered(1, k, 101, k);
        let mut out = show(c.plan(k, 20..22, 20));
        out.sort();
        assert_eq!(out, ["r20", "r21", "x100", "x101"]);
    }

    #[test]
    fn a_stale_render_never_replaces_a_newer_one() {
        let mut c = RenderCache::default();
        let (old, new) = (key(1, 800), key(1, 1200));
        c.rendered(0, new, 7, new);
        assert_eq!(show(c.rendered(0, old, 6, new)), ["x6"]);
        assert_eq!(c.get(0), Some(&7));
        // but it beats a blank page, and replaces an older one
        c.rendered(1, old, 8, new);
        assert_eq!(show(c.rendered(1, key(1, 900), 9, new)), ["x8"]);
    }

    #[test]
    fn keys_clamp_their_width() {
        let check = [
            (700.0, 2.0, 1400),
            (2000.0, 2.0, 3000),
            (4.0, 1.0, 16),
            (700.4, 1.0, 700),
        ];
        for (w, scale, want) in check {
            assert_eq!(
                RenderKey::new(0, w, scale, Rotation(0)).width,
                want,
                "{w}x{scale}"
            );
        }
    }
}
