//! The minimap (iter-864's widget4 N1) at the system bar's centre: one pill with the window's
//! name, a hairline, then its columns as blocks, each as wide as its column's aspect. The focused
//! block is raised with its kind's icon, blue (the agent's state colour while it works or asks);
//! blocks off screen are faded; a frame rings the blocks on screen; an unfocused asking agent's
//! block has an amber line along its foot.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Div, div, prelude::*, px};
use valerie_proto::Status;

use super::strip::{AGENT, ColId, Placed};
use super::view::Shell;
use crate::agents::composer_layout::width_probe;
use crate::mover::{Over, Place, over};
use crate::theme::{Theme, size};
use el::pill;

#[path = "minimap_el.rs"]
mod el;
#[path = "minimap_place.rs"]
mod place;
pub use place::*;

/// A block in the pill's row, px from the row's left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Block {
    pub id: ColId,
    pub x: f32,
    pub w: f32,
    pub focused: bool,
    pub shown: bool,
}

/// The blocks for columns `placed` in a viewport `vp` px wide and `h` tall: laid out in iter-864's
/// mockup px, then scaled and each edge rounded to half a px, as it drew them.
pub fn blocks(placed: &[Placed], vp: f32, h: f32, focused: ColId) -> Vec<Block> {
    let half = |v: f32| (size::cp(v) * 2.0).round() / 2.0;
    let mut x = 0.0;
    let mut out = Vec::with_capacity(placed.len());
    for p in placed {
        let aspect = if h > 0.0 { p.w / h } else { 1.0 };
        let w = (size::MINI_W_PER_ASPECT * aspect).clamp(size::MINI_MIN_W, size::MINI_MAX_W);
        let (x0, x1) = (half(x), half(x + w));
        out.push(Block {
            id: p.id,
            x: x0,
            w: x1 - x0,
            focused: p.id == focused,
            shown: p.x < vp && p.x + p.w > 0.0,
        });
        x += w + size::MINI_GAP;
    }
    out
}

/// The run of blocks on screen (its left, its width), which the frame rings.
pub fn run(blocks: &[Block]) -> Option<(f32, f32)> {
    let mut on = blocks
        .iter()
        .skip_while(|b| !b.shown)
        .take_while(|b| b.shown);
    let first = on.next()?;
    let last = on.last().unwrap_or(first);
    Some((first.x, last.x + last.w - first.x))
}

/// The system bar's parts' widths as last laid out (the host tabs, the status corner), which
/// place the pill.
#[derive(Default)]
pub struct BarParts {
    tabs: Rc<Cell<f32>>,
    corner: Rc<Cell<f32>>,
    ring: Place,
}

/// The pill's text and blocks: the window's name, its shaped width, the blocks at full width.
pub struct Mini {
    pub name: String,
    pub name_w: f32,
    pub row: Vec<Block>,
}

impl Mini {
    /// The pill at its narrowest: the whole name, every block squeezed.
    pub fn least_w(&self) -> f32 {
        pill_w(self.name_w, least(self.row.len()))
    }
}

impl Shell {
    /// The minimap's blocks for the columns as placed on the stage now, at full width.
    pub(super) fn mini_row(&self) -> Vec<Block> {
        let (stage_w, sheet_h) = self.stage;
        let vp = stage_w - 2.0 * size::STRIP_GAP();
        blocks(&self.placed, vp, sheet_h, self.strip.focused())
    }

    /// Draw just the moving outline over the cached bar, in the room the
    /// full-size minimap reserved. A squeezed minimap draws its own outline.
    pub(super) fn ring_over(&self, theme: &Theme) -> Over {
        let frame = self
            .glide
            .ring()
            .filter(|_| !self.snapshots.active())
            .map(|r| el::frame(r, theme));
        let row = div().relative().size_full().children(frame);
        over(&self.bar_parts.ring, row.into_any_element())
    }

    /// The same outline as the live minimap, over the composited frame.
    pub(super) fn slide_ring(&self, scale: f32, ink: gpui::Hsla) -> Option<gpui::Quad> {
        let at = self.bar_parts.ring.bounds()?;
        let (x, w) = self.glide.ring()?;
        let o = size::MINI_FRAME_OUT();
        let bounds = gpui::Bounds::new(
            at.origin + gpui::point(px(x - o), px(-o)),
            gpui::size(px(w + 2.0 * o), px(size::MINI_H() + 2.0 * o)),
        )
        .scale(scale);
        Some(gpui::Quad {
            bounds,
            content_mask: gpui::ContentMask { bounds },
            background: gpui::transparent_black().into(),
            border_color: ink.opacity(0.35),
            corner_radii: gpui::Corners::all(px(size::MINI_BLOCK_RADIUS() + o)).scale(scale),
            border_widths: gpui::Edges::all(px(1.0)).scale(scale),
            ..Default::default()
        })
    }

    /// The system bar `bar_w` wide: the host `tabs` on its left, the status `corner` on its right
    /// and the minimap's pill between them, its blocks squeezed to the room they leave (the name
    /// cut only when even the narrowest blocks don't fit; no pill when even no name doesn't).
    pub(super) fn system_bar(
        &self,
        (tabs, corner): (Div, Div),
        mini: Mini,
        bar_w: f32,
        theme: &Theme,
        cx: &App,
    ) -> Div {
        let p = &self.bar_parts;
        let note = super::features::sent_note::chip(theme, cx);
        let tabs = tabs
            .children(note)
            .relative()
            .child(width_probe(p.tabs.clone()));
        let corner = corner.relative().child(width_probe(p.corner.clone()));
        let bar = crate::chrome::titlebar(super::bars::system(tabs, corner, theme));
        let Mini {
            name,
            name_w,
            mut row,
        } = mini;
        let full = row_w(&row);
        let at = place(bar_w, (p.tabs.get(), p.corner.get()), name_w, &mut row);
        p.ring.clear();
        let ring = if row_w(&row) < full {
            div()
                .absolute()
                .size_full()
                .children(run(&row).map(|r| el::frame(r, theme)))
        } else {
            div().absolute().size_full().child(p.ring.mark())
        };
        let tint = match self.shown_agent(cx).map(|a| a.status) {
            Some(Status::Busy) => Some(theme.status().work),
            Some(Status::Waiting) => Some(theme.mark_need),
            _ => None,
        };
        let placed = at.map(|(x, cut)| {
            let pill = pill(
                &name,
                cut.is_some(),
                &row,
                ring,
                |id| self.glyph(id),
                tint,
                theme,
            );
            (div().absolute().top_0().bottom_0().left(px(x)))
                .flex()
                .items_center()
                .child(pill.when_some(cut, |d, w| d.max_w(px(w))))
        });
        div().relative().flex_none().child(bar).children(placed)
    }

    /// A column's kind icon.
    fn glyph(&self, id: ColId) -> &'static str {
        if id == AGENT {
            "rail-chat"
        } else if self.todo == Some(id) {
            "square-check"
        } else if self.terms.iter().any(|(t, _)| *t == id) {
            "col-term"
        } else {
            "file"
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(id: ColId, x: f32, w: f32) -> Placed {
        Placed {
            id,
            x,
            w,
            y: [0.0, 1.0],
        }
    }

    #[test]
    fn blocks_follow_the_columns_aspect_and_view() {
        // a 1000 x 800 viewport: the agent column two thirds, a terminal a third, one off screen
        let placed = [at(0, 0.0, 660.0), at(1, 670.0, 330.0), at(2, 1010.0, 330.0)];
        let b = blocks(&placed, 1000.0, 800.0, 1);
        let w: Vec<f32> = b.iter().map(|b| b.w).collect();
        assert_eq!(
            w,
            [17.0, 11.0, 11.5],
            "26 mockup px per aspect unit, never under 14, × 0.8 to half px"
        );
        assert_eq!(b[1].x, 19.0);
        assert_eq!(
            b.iter().map(|b| (b.focused, b.shown)).collect::<Vec<_>>(),
            [(false, true), (true, true), (false, false)]
        );
        assert_eq!(
            run(&b),
            Some((0.0, 30.0)),
            "the frame rings the two on screen"
        );
        // a whole-window column: the widest block
        assert_eq!(blocks(&[at(0, 0.0, 2000.0)], 2000.0, 800.0, 0)[0].w, 35.0);
    }

    #[test]
    fn the_run_starts_at_the_first_block_on_screen() {
        let placed = [at(0, -700.0, 660.0), at(1, 0.0, 500.0), at(2, 510.0, 490.0)];
        let b = blocks(&placed, 1000.0, 800.0, 2);
        assert_eq!(run(&b).map(|r| r.0), Some(b[1].x));
        assert_eq!(run(&[]), None);
    }
}
