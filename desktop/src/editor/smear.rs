//! The smear cursor (iter-864's motion/smear.rs, Neovide's): the cursor's quad as four corner springs; on a jump the corners facing the way it goes settle in 60 ms and those behind in 120 ms, so it stretches along the path and closes on arrival; a move of one or two cells along a row (typing) settles in 40 ms with no trail. At rest it asks for no frames.

use std::time::Instant;

use crate::motion::{Spring, omega_for_settle};

const LEAD: f32 = omega_for_settle(0.060);
const TRAIL: f32 = omega_for_settle(0.120);
const SHORT: f32 = omega_for_settle(0.040);
/// The longest step a frame takes (a late frame doesn't jump the springs).
const MAX_DT: f32 = 1.0 / 30.0;
/// Corner directions from the centre, clockwise from the top-left (y down).
const DIRS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

/// A rectangle in px: x, y, width, height.
pub type Rect = [f32; 4];

fn corners(r: Rect) -> [(f32, f32); 4] {
    let [x, y, w, h] = r;
    [(x, y), (x + w, y), (x + w, y + h), (x, y + h)]
}

#[derive(Clone, Debug, PartialEq)]
pub struct Smear {
    xs: [Spring; 4],
    ys: [Spring; 4],
    target: Rect,
    /// The cell it heads for (row, col), to tell a short move.
    cell: (usize, usize),
}

impl Smear {
    pub fn new(at: Rect, cell: (usize, usize)) -> Smear {
        let spring = |v: f32| Spring::new(v, TRAIL);
        let c = corners(at);
        Smear {
            xs: c.map(|p| spring(p.0)),
            ys: c.map(|p| spring(p.1)),
            target: at,
            cell,
        }
    }

    /// Heads for `to` at `cell`: a short move along a row, a smear otherwise; nothing when it is
    /// already heading there.
    pub fn go(&mut self, to: Rect, cell: (usize, usize)) {
        if to == self.target {
            return;
        }
        let short = cell.0 == self.cell.0 && cell.1.abs_diff(self.cell.1) <= 2;
        let now = self.corners();
        let (cx, cy) = now
            .iter()
            .fold((0.0, 0.0), |a, p| (a.0 + p.0 / 4.0, a.1 + p.1 / 4.0));
        let [x, y, w, h] = to;
        let (dx, dy) = (x + w / 2.0 - cx, y + h / 2.0 - cy);
        let len = dx.hypot(dy);
        let leads = if len > 1e-3 && len.is_finite() {
            let align = DIRS.map(|(ex, ey)| (ex * dx + ey * dy) / len);
            let m = align.iter().fold(0.0_f32, |m, a| m.max(a.abs()));
            align.map(|a| (a / m + 1.0) / 2.0)
        } else {
            [1.0; 4]
        };
        for (i, p) in corners(to).into_iter().enumerate() {
            let omega = if short {
                SHORT
            } else {
                TRAIL + (LEAD - TRAIL) * leads[i]
            };
            let keep = |s: &Spring, to: f32| s.toward(to, omega);
            self.xs[i] = keep(&self.xs[i], p.0);
            self.ys[i] = keep(&self.ys[i], p.1);
        }
        (self.target, self.cell) = (to, cell);
    }

    /// Carried `dy` px down with the text under it (a scroll moved it `rows` rows), still
    /// heading where it was.
    pub fn shift(&mut self, dy: f32, rows: i64) {
        for y in &mut self.ys {
            y.shift(dy);
        }
        self.target[1] += dy;
        self.cell.0 = self.cell.0.saturating_add_signed(rows as isize);
    }

    /// At `to` now (first placement, a resize, a held key).
    pub fn set(&mut self, to: Rect, cell: (usize, usize)) {
        *self = Smear::new(to, cell);
    }

    /// At its target now (a held key's release).
    pub fn land(&mut self) {
        *self = Smear::new(self.target, self.cell);
    }

    /// The quad now, clockwise from the top-left.
    pub fn corners(&self) -> [(f32, f32); 4] {
        std::array::from_fn(|i| (self.xs[i].pos(), self.ys[i].pos()))
    }

    pub fn moving(&self) -> bool {
        self.xs.iter().chain(&self.ys).any(Spring::moving)
    }

    /// Moves `dt` seconds on; true while a corner still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut moving = false;
        for s in self.xs.iter_mut().chain(&mut self.ys) {
            moving |= s.step(dt);
        }
        moving
    }
}

/// The seconds since the `last` frame (0 for the first), the clock set to now.
pub fn tick(last: &mut Option<Instant>) -> f32 {
    let now = Instant::now();
    let dt = last.map_or(0.0, |t| (now - t).as_secs_f32().min(MAX_DT));
    *last = Some(now);
    dt
}

/// A smear on the frame clock: placed at once the first time, stepped by the time since the
/// last frame while it moves, and no frames asked for once it rests.
#[derive(Default)]
pub struct Glide {
    smear: Option<Smear>,
    last: Option<Instant>,
}

impl Glide {
    /// Heads for `to` at `cell` (`snap`: there at once) and steps this frame; true while it
    /// still moves (the caller asks for the next frame).
    pub fn frame(&mut self, to: Rect, cell: (usize, usize), snap: bool) -> bool {
        match self.smear.as_mut() {
            None => self.smear = Some(Smear::new(to, cell)),
            Some(s) if snap => s.set(to, cell),
            Some(s) => s.go(to, cell),
        }
        let Some(s) = self.smear.as_mut().filter(|s| s.moving()) else {
            self.last = None;
            return false;
        };
        let moving = s.step(tick(&mut self.last));
        if !moving {
            self.last = None;
        }
        moving
    }

    /// Carried `dy` px down with a scroll of `rows` rows, unless it rests at `to` (a scroll
    /// that kept the cursor's screen row: Ctrl-d); true when it rides with the text.
    pub fn ride(&mut self, to: Rect, dy: f32, rows: i64) -> bool {
        let Some(s) = self.smear.as_mut() else {
            return false;
        };
        if s.target == to && !s.moving() {
            return false;
        }
        s.shift(dy, rows);
        true
    }

    /// Its quad now, moving or not.
    pub fn at(&self) -> Option<[(f32, f32); 4]> {
        self.smear.as_ref().map(Smear::corners)
    }

    /// At its target now (a held key's release).
    pub fn land(&mut self) {
        if let Some(s) = self.smear.as_mut() {
            s.land();
        }
    }

    /// The quad to draw while it travels.
    pub fn quad(&self) -> Option<[(f32, f32); 4]> {
        self.smear
            .as_ref()
            .filter(|s| s.moving())
            .map(Smear::corners)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jump_down_stretches_then_settles_on_the_target() {
        let mut s = Smear::new([0.0, 0.0, 8.0, 20.0], (0, 0));
        s.go([0.0, 200.0, 8.0, 20.0], (10, 0));
        s.step(0.03);
        let c = s.corners();
        assert!(
            c[3].1 - c[0].1 > 20.0,
            "the leading bottom ran ahead: {c:?}"
        );
        while s.step(1.0 / 120.0) {}
        assert_eq!(s.corners(), corners([0.0, 200.0, 8.0, 20.0]));
        assert!(!s.moving());
    }

    #[test]
    fn typing_moves_every_corner_together() {
        let mut s = Smear::new([0.0, 0.0, 8.0, 20.0], (0, 0));
        s.go([8.0, 0.0, 8.0, 20.0], (0, 1));
        s.step(0.01);
        let c = s.corners();
        assert!((c[1].0 - c[0].0 - 8.0).abs() < 0.01, "no stretch: {c:?}");
    }
}
