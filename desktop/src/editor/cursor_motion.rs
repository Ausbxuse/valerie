//! The grid's motion (iter-864's pane/cursor.rs and hold.rs): each frame the cursor's cell becomes the smear's target and a scrolled window's rows glide (scroll_glide.rs), stepped by the time since the last frame, with frames asked for only while something moves; the cursor lands at once on its first placement, unfocused, and while a key is held (auto-repeat) or for 80 ms after its release, when nvim's last moves still come, and a scroll then doesn't glide. A cursor that kept its text line through a scroll rides with the text.

use std::time::{Duration, Instant};

use gpui::Window;

use super::grid::Grid;
use super::redraw::{Screen, Shape};
use super::scroll_glide::Slide;
use super::smear::{Glide, Rect, tick};
use super::view::EditorView;
use crate::theme::size as sz;

/// How long after a held key's release nvim's last moves still land at once.
const RELEASE_SNAP: Duration = Duration::from_millis(80);

#[derive(Default)]
pub struct Motion {
    smear: Glide,
    held: bool,
    released: Option<Instant>,
    slide: Slide,
    /// The last frame's step of the slide.
    slid: Option<Instant>,
    /// The screen and the cursor as of the last flush.
    shown: (Grid, (usize, usize)),
    /// A scroll the cursor came through (px and rows its text moved up), to ride or not.
    scrolled: Option<(f32, i64)>,
    /// The cursor is drawn with the gliding text.
    rides: bool,
}

impl Motion {
    /// A key went down (`repeat`: by auto-repeat).
    pub fn key(&mut self, repeat: bool) {
        self.held |= repeat;
    }

    /// A key came up: a held one lands the cursor and keeps landing nvim's moves a moment.
    pub fn release(&mut self) {
        if std::mem::take(&mut self.held) {
            self.released = Some(Instant::now() + RELEASE_SNAP);
            self.smear.land();
        }
    }

    /// A key is held, or was a moment ago: the cursor lands at once.
    pub(super) fn holding(&self) -> bool {
        self.held || self.released.is_some_and(|t| Instant::now() < t)
    }

    /// The quad to draw while the cursor travels or rides a glide, in px from the grid's origin.
    pub fn quad(&self) -> Option<[(f32, f32); 4]> {
        if !self.rides {
            return self.smear.quad();
        }
        let dy = self.slide.offset();
        self.smear.at().map(|q| q.map(|(x, y)| (x, y + dy)))
    }

    /// The glide of the scrolled region, while it moves.
    pub fn slide(&self) -> &Slide {
        &self.slide
    }

    /// nvim flushed `s`: a window that scrolled starts its glide, the cursor noted when it was
    /// in it.
    pub fn flushed(&mut self, s: &mut Screen) {
        let scrolled = s.scrolled().filter(|_| !self.holding());
        let lh = sz::EDIT_LINE();
        let dy = self.slide.flush((&self.shown.0, &s.grid), scrolled, lh);
        let (row, col) = self.shown.1;
        if let (Some(dy), Some((r, _))) = (dy, scrolled)
            && (r.top..r.bot).contains(&row)
            && (r.left..r.right).contains(&col)
        {
            self.scrolled = Some((dy, (dy / lh).round() as i64));
        }
        self.shown = (s.grid.clone(), s.cursor);
    }
}

/// The cursor's box on the grid for its shape.
fn target(cell: (usize, usize), shape: Shape, wide: bool, cw: f32) -> Rect {
    let (x, y, lh) = (
        cell.1 as f32 * cw,
        cell.0 as f32 * sz::EDIT_LINE(),
        sz::EDIT_LINE(),
    );
    let w = if wide { 2.0 * cw } else { cw };
    match shape {
        Shape::Block => [x, y, w, lh],
        Shape::Vertical(_) => [x, y, sz::EDIT_BEAM, lh],
        Shape::Horizontal(p) => {
            let h = (lh * f32::from(p) / 100.0).max(1.0);
            [x, y + lh - h, w, h]
        }
    }
}

impl EditorView {
    /// Moves the smear toward the cursor for this frame; asks for the next one while it moves.
    pub(super) fn move_cursor(&mut self, focused: bool, window: &mut Window) {
        let s = &self.screen;
        let cell = s.cursor;
        let wide = s
            .grid
            .row(cell.0)
            .get(cell.1 + 1)
            .is_some_and(|c| c.text.is_empty());
        let to = target(cell, s.shape(), wide, self.cell_w);
        let m = &mut self.motion;
        if let Some((dy, rows)) = m.scrolled.take() {
            m.rides = m.smear.ride(to, -dy, -rows);
        }
        let snap = !focused || m.holding();
        let smearing = m.smear.frame(to, cell, snap);
        let sliding = m.slide.moving() && m.slide.step(tick(&mut m.slid));
        if !sliding {
            (m.slid, m.rides) = (None, false);
        }
        if smearing || sliding {
            crate::asks::frame(window, "editor:cursor");
        }
    }
}
