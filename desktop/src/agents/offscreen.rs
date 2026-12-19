//! A long reply's blocks out of sight take their remembered height and nothing else: a 45 KB
//! reply laid out whole was 35 ms of every frame the thread scrolled.
//!
//! A height holds for the thread's width and the scales it was laid out at; a reply that grows
//! (it streams) keeps those of the blocks it had.
//!
//! API: `width_probe()` before the thread's list; `parsed(id, markdown, parse) -> Rc<Page>` (a
//! reply's blocks, parsed once), `Page::block(i, build)`: block `i`, built only while it shows
//! or its height isn't known; while the thread scrolls, one in view is kept as last drawn
//! (`kept_block`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use gpui::{
    AnyElement, App, AvailableSpace, Bounds, Element, ElementId, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Style, Styled, Window, canvas, px, relative,
    size,
};

use super::kept_block::kept;
use super::prose::{Block, gap};
use crate::theme::size::scale;

/// Replies kept; past it they start over.
const KEPT: usize = 512;
/// A block this close to the thread's edge is built already.
const NEAR: f32 = 64.0;

/// What a height was laid out at: the thread's width, the UI's scale and the screen's (bits).
type At = [u32; 3];

/// A block laid out whole: at what, and its height with the rounding of the next one's place
/// (heights alone, each rounded to a pixel, would add up to another total).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Laid {
    at: At,
    height: f32,
}

thread_local! {
    static PAGES: RefCell<HashMap<String, Rc<Page>>> = RefCell::default();
    static WIDTH: Cell<f32> = const { Cell::new(0.0) };
}

/// Tells the thread's width before its rows are laid out.
pub fn width_probe() -> impl IntoElement {
    let tell = |b: Bounds<Pixels>, _: &mut Window, _: &mut App| WIDTH.set(b.size.width / px(1.0));
    canvas(tell, |_, _, _, _| ()).absolute().size_full()
}

fn now(window: &Window) -> At {
    [WIDTH.get(), scale(), window.scale_factor()].map(f32::to_bits)
}

/// A reply's blocks and how each was last laid out.
pub struct Page {
    hash: u64,
    pub blocks: Vec<Block>,
    laid: RefCell<Vec<Option<Laid>>>,
    /// The block laid out last, and its top.
    last: Cell<Option<(usize, f32)>>,
}

/// Reply `id`'s blocks, from `parse` when its `markdown` is new.
pub fn parsed(id: &str, markdown: &str, parse: impl FnOnce(&str) -> Vec<Block>) -> Rc<Page> {
    let mut hash = DefaultHasher::new();
    markdown.hash(&mut hash);
    let hash = hash.finish();
    PAGES.with_borrow_mut(|pages| {
        let was = pages.get(id);
        if let Some(page) = was.filter(|p| p.hash == hash) {
            return page.clone();
        }
        let page = Rc::new(Page::new(hash, parse(markdown), was.map(Rc::as_ref)));
        if pages.len() >= KEPT {
            pages.clear();
        }
        pages.insert(id.to_owned(), page.clone());
        page
    })
}

impl Page {
    /// `blocks`, with the heights `was` had for those that are the same and followed by the same.
    fn new(hash: u64, blocks: Vec<Block>, was: Option<&Page>) -> Page {
        let mut laid = vec![None; blocks.len()];
        if let Some(was) = was {
            let same = blocks.iter().zip(&was.blocks).take_while(|(a, b)| a == b);
            let kept = same.count().saturating_sub(1);
            laid[..kept].copy_from_slice(&was.laid.borrow()[..kept]);
        }
        Page {
            hash,
            blocks,
            laid: RefCell::new(laid),
            last: Cell::new(None),
        }
    }

    /// Block `i`'s height, if it was laid out `at` this.
    fn height(&self, i: usize, at: At) -> Option<f32> {
        let laid = self.laid.borrow()[i]?;
        (laid.at == at).then_some(laid.height)
    }

    /// Block `i` was laid out whole, its top at `top`: its height, and the exact one of the
    /// block before it when that was too.
    fn record(&self, i: usize, at: At, top: f32, height: f32) {
        let mut laid = self.laid.borrow_mut();
        laid[i] = Some(Laid { at, height });
        if let Some((prev, was)) = self.last.replace(Some((i, top)))
            && prev + 1 == i
        {
            let height = top - was - gap(Some(&self.blocks[prev]), &self.blocks[i]);
            laid[prev] = Some(Laid { at, height });
        }
    }

    /// Block `i`, drawn by `build`. What changes its height by itself (a picture, a figure) is
    /// always built.
    pub fn block(
        self: &Rc<Self>,
        (i, look): (usize, u64),
        build: impl FnOnce() -> AnyElement + 'static,
    ) -> AnyElement {
        if matches!(self.blocks[i], Block::Image(_) | Block::Figure { .. }) {
            return build();
        }
        Lazy {
            page: self.clone(),
            i,
            look,
            build: Some(Box::new(build)),
        }
        .into_any_element()
    }
}

struct Lazy {
    page: Rc<Page>,
    i: usize,
    /// What the block draws from besides its text (`kept_block::look`).
    look: u64,
    build: Option<Box<dyn FnOnce() -> AnyElement>>,
}

impl IntoElement for Lazy {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for Lazy {
    /// The block laid out with the thread (its size not known yet), or none.
    type RequestLayoutState = Option<AnyElement>;
    type PrepaintState = Option<AnyElement>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        if let Some(height) = self.page.height(self.i, now(window)) {
            let mut style = Style::default();
            style.size.width = relative(1.0).into();
            style.size.height = px(height).into();
            style.flex_shrink = 0.0;
            return (window.request_layout(style, [], cx), None);
        }
        let mut el = self.build.take().map(|b| b());
        let id = match &mut el {
            Some(el) => el.request_layout(window, cx),
            None => window.request_layout(Style::default(), [], cx),
        };
        (id, el)
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        laid: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) -> Self::PrepaintState {
        if let Some(mut el) = laid.take() {
            let (top, height) = (bounds.top() / px(1.0), bounds.size.height / px(1.0));
            self.page.record(self.i, now(window), top, height);
            el.prepaint(window, cx);
            return Some(el);
        }
        let shown = window.content_mask().bounds.dilate(px(NEAR));
        if !shown.intersects(&bounds) {
            return None;
        }
        let build = self.build.take()?;
        let mut el = match crate::still::moving() {
            true => kept((self.page.hash, self.i), now(window), self.look, build, cx),
            false => build(),
        };
        let room = size(bounds.size.width.into(), AvailableSpace::MaxContent);
        el.layout_as_root(room, window, cx);
        el.prepaint_at(bounds.origin, window, cx);
        Some(el)
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut Self::RequestLayoutState,
        el: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        if let Some(el) = el {
            el.paint(window, cx);
        }
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AT: At = [1, 2, 3];

    fn page(id: &str, markdown: &str) -> Rc<Page> {
        parsed(id, markdown, super::super::prose::blocks)
    }

    #[test]
    fn heights_hold_for_their_width_and_scale_and_the_blocks_a_stream_keeps() {
        let one = page("r", "a\n\nb\n\nc");
        assert!(Rc::ptr_eq(&one, &page("r", "a\n\nb\n\nc")), "parsed once");
        for i in 0..3 {
            one.record(i, AT, 50.0 * i as f32, 20.0);
        }
        assert_eq!(one.height(2, AT), Some(20.0));
        assert_eq!(one.height(2, [9, 2, 3]), None, "another width");
        let more = page("r", "a\n\nb\n\nc goes on\n\nd");
        let known: Vec<bool> = (0..4).map(|i| more.height(i, AT).is_some()).collect();
        assert_eq!(known, [true, false, false, false]);
    }

    #[test]
    fn a_height_reaches_to_the_next_block() {
        let p = page("h", "a\n\nb");
        let gap = gap(Some(&p.blocks[0]), &p.blocks[1]);
        p.record(0, AT, 10.0, 20.5);
        p.record(1, AT, 30.0 + gap, 20.5);
        let first = p.height(0, AT).unwrap();
        assert!((first - 20.0).abs() < 0.01, "its rounding undone: {first}");
        assert_eq!(p.height(1, AT), Some(20.5));
    }
}
