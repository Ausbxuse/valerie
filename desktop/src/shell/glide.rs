//! The strip's motion: each column's x glides to its place on a critically damped spring that
//! settles in about 150 ms (iter-864's pane spring), header and body as one solid sheet (a fade drew
//! the two in different strengths, a flash). A column outside the run on screen goes wholly past
//! the edge, so none rests half in view; the minimap's frame glides to the run on the same spring (a
//! window switch snaps all of it). Widths jump. Nothing ticks at rest: `step` says whether another
//! frame is needed.

use std::collections::HashMap;

use super::strip::{ColId, Placed};
use crate::motion::{Spring, omega_for_settle};

/// iter-864's pane spring: 99 % of the way at 150 ms.
const OMEGA: f32 = omega_for_settle(0.150);
/// Closer than this (px) is there (iter-864's strip: 0.25).
const PRECISION: f32 = 0.25;
/// How far past the edge a column outside the run rests: clear of its own shadow.
const CLEAR: f32 = 40.0;

#[derive(Default)]
pub struct Glide {
    cols: HashMap<ColId, Spring>,
    /// The minimap frame's left and width (minimap px).
    ring: Option<(Spring, Spring)>,
}

impl Glide {
    /// Aims every column at its place in a strip `vp` wide. A new column comes out of the right
    /// edge of `from` (the column focused before); `snap` puts everything in place at
    /// once (the first frame, a resized window).
    pub fn aim(&mut self, placed: &[Placed], from: Option<ColId>, snap: bool, vp: f32) {
        let edge = from
            .and_then(|id| self.cols.get(&id).zip(placed.iter().find(|p| p.id == id)))
            .map(|(x, p)| x.pos() + p.w);
        self.cols.retain(|id, _| placed.iter().any(|p| p.id == *id));
        for p in placed {
            let to = rest(p, vp);
            let spring = |v| Spring::new(v, OMEGA).with_precision(PRECISION);
            let x = self.cols.entry(p.id);
            let x = x.or_insert_with(|| spring(edge.unwrap_or(to)));
            if snap {
                *x = spring(to);
            }
            x.retarget(to);
        }
    }

    /// Aims the minimap's frame at `to` (left, width); `snap` puts it there at once.
    pub fn aim_ring(&mut self, to: Option<(f32, f32)>, snap: bool) {
        let spring = |v| Spring::new(v, OMEGA).with_precision(PRECISION);
        self.ring = match (to, self.ring.take()) {
            (Some((x, w)), Some((mut sx, mut sw))) if !snap => {
                sx.retarget(x);
                sw.retarget(w);
                Some((sx, sw))
            }
            (Some((x, w)), _) => Some((spring(x), spring(w))),
            (None, _) => None,
        };
    }

    /// Where the minimap's frame is drawn now (left, width).
    pub fn ring(&self) -> Option<(f32, f32)> {
        self.ring.map(|(x, w)| (x.pos(), w.pos()))
    }

    /// Moves `dt` seconds on; true while anything still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        // Long gaps between frames (the first after rest) count as one frame.
        let dt = dt.min(1.0 / 30.0);
        for x in self.cols.values_mut() {
            x.step(dt);
        }
        if let Some((x, w)) = self.ring.as_mut() {
            x.step(dt);
            w.step(dt);
        }
        self.moving()
    }

    pub fn moving(&self) -> bool {
        self.cols.values().any(Spring::moving)
            || self.ring.is_some_and(|(x, w)| x.moving() || w.moving())
    }

    /// Where the column is drawn now.
    pub fn x(&self, id: ColId) -> Option<f32> {
        self.cols.get(&id).map(Spring::pos)
    }
}

/// Where a column rests in the strip `vp` wide: its place when it is wholly in view (or covers all
/// of it), else wholly past the edge it is nearer to.
pub(super) fn rest(p: &Placed, vp: f32) -> f32 {
    let inside = p.x >= -0.5 && p.x + p.w <= vp + 0.5;
    let covers = p.x <= 0.5 && p.x + p.w >= vp - 0.5;
    match inside || covers {
        true => p.x,
        false if p.x < 0.0 => p.x.min(-p.w - CLEAR),
        false => p.x.max(vp + CLEAR),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VP: f32 = 1000.0;

    fn at(id: ColId, x: f32) -> Placed {
        Placed {
            id,
            x,
            w: 500.0,
            y: [0.0, 1.0],
        }
    }

    #[test]
    fn settles_in_about_150_ms_without_overshoot() {
        let mut g = Glide::default();
        g.aim(&[at(0, 0.0)], None, true, VP);
        assert!(!g.moving());
        g.aim(&[at(0, -1000.0)], None, false, VP);
        let mut t = 0.0;
        while g.step(1.0 / 120.0) {
            t += 1.0 / 120.0;
            let x = g.x(0).unwrap();
            assert!((-1000.0..=0.0).contains(&x), "no overshoot: {x}");
            if (t - 0.150_f32).abs() < 0.004 {
                assert!(x < -985.0, "99 % there at 150 ms: {x}");
            }
        }
        assert!(t < 0.3, "at rest after {t}s");
        assert_eq!(g.x(0), Some(-1000.0));
    }

    #[test]
    fn a_new_column_comes_out_of_the_focused_one_and_snap_places_it() {
        let mut g = Glide::default();
        g.aim(&[at(0, 0.0)], None, true, VP);
        g.aim(&[at(0, -200.0), at(1, 310.0)], Some(0), false, VP);
        assert_eq!(g.x(1), Some(500.0));
        g.aim(&[at(0, -200.0), at(1, 310.0)], Some(0), true, VP);
        assert_eq!(
            (g.x(0), g.x(1), g.moving()),
            (Some(-500.0 - CLEAR), Some(310.0), false)
        );
        g.aim(&[at(0, 0.0)], None, true, VP);
        assert_eq!(g.x(1), None, "a closed column is forgotten");
    }

    #[test]
    fn a_column_outside_the_run_rests_wholly_past_its_edge() {
        let mut g = Glide::default();
        g.aim(&[at(0, 0.0), at(1, 510.0)], None, true, VP);
        g.aim(
            &[at(0, -200.0), at(1, 310.0), at(2, 820.0)],
            Some(1),
            false,
            VP,
        );
        while g.step(1.0 / 120.0) {}
        assert_eq!(g.x(0), Some(-500.0 - CLEAR), "left: not half in view");
        assert_eq!((g.x(1), g.x(2)), (Some(310.0), Some(VP + CLEAR)));
    }

    #[test]
    fn the_minimap_frame_glides_and_a_switch_snaps_it() {
        let mut g = Glide::default();
        g.aim_ring(Some((0.0, 20.0)), false);
        assert_eq!(g.ring(), Some((0.0, 20.0)), "the first frame stands");
        g.aim_ring(Some((22.0, 40.0)), false);
        assert!(g.step(0.016) && g.ring().unwrap().0 < 22.0, "on its way");
        for _ in 0..20 {
            g.step(0.016);
        }
        assert_eq!(g.ring(), Some((22.0, 40.0)));
        assert!(!g.moving());
        g.aim_ring(Some((0.0, 20.0)), true);
        assert_eq!(g.ring(), Some((0.0, 20.0)), "a switch snaps");
    }
}
