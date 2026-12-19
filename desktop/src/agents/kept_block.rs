//! While the thread scrolls, a long reply's block in view is a view of its own, drawn from its
//! last frame where it now is when only its place changed (gpui's `AnyView::kept`): built, laid
//! out and painted again each frame, the blocks in view were a quarter of a scroll's frame. At
//! rest the blocks are drawn afresh (`offscreen`), so the mouse's hit areas are their own again.
//!
//! API: `look(...)` (what a reply's blocks draw from besides themselves), `kept(page, i, look,
//! build, cx)`: block `i` of the page with that hash, as a view kept while it only moves.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher, Hash};

use super::copy::Copied;
use super::prose_el::Media;
use super::prose_text::Sel;
use gpui::{
    AnyElement, AnyView, App, AppContext, Context, Entity, IntoElement, Render, Window, div,
};

/// Block views kept; past it they start over.
const KEPT: usize = 256;

/// A block of a reply, drawn by the builder its reply handed over for this frame.
struct BlockView {
    build: Option<Box<dyn FnOnce() -> AnyElement>>,
}

impl Render for BlockView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        match self.build.take() {
            Some(build) => build(),
            None => div().into_any_element(),
        }
    }
}

thread_local! {
    static VIEWS: RefCell<HashMap<(u64, usize), Entity<BlockView>>> = RefCell::default();
}

fn hash(of: impl Hash) -> u64 {
    BuildHasherDefault::<DefaultHasher>::default().hash_one(of)
}

/// What a reply's blocks draw from besides their own text: the mouse selection in its row, the
/// copy button showing its check, where its pictures come from.
pub fn look(sel: &Sel, copied: &Copied, media: &Media) -> u64 {
    let sel = (sel.row, format!("{:?}", sel.sel), sel.note);
    hash((sel, copied.shown(), &media.dir, &media.host))
}

/// Block `i` of the page hashed `page`, laid out at `at`, as a view: replayed from its last frame
/// while nothing it draws from (`look`) changed and it only moved.
pub fn kept(
    (page, i): (u64, usize),
    at: [u32; 3],
    look: u64,
    build: Box<dyn FnOnce() -> AnyElement>,
    cx: &mut App,
) -> AnyElement {
    let view = VIEWS.with_borrow_mut(|views| {
        if views.len() >= KEPT && !views.contains_key(&(page, i)) {
            views.clear();
        }
        views
            .entry((page, i))
            .or_insert_with(|| cx.new(|_| BlockView { build: None }))
            .clone()
    });
    view.update(cx, |v, _| v.build = Some(build));
    AnyView::from(view)
        .kept(hash((page, i, at, look)))
        .into_any_element()
}
