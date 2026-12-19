//! The rail's tiles in motion: a tile dragged up or down (`Drag`: where it would land, how far the
//! others make room), and every tile gliding to its place on a spring (`RailGlide`) when the
//! order changes — a drop, `Alt-Shift-q`…, tmux's own order — or a drag ends.

use std::collections::HashMap;
use std::time::Instant;

use crate::motion::{Spring, omega_for_settle};

/// iter-864's pane spring: 99 % of the way at 150 ms (the strip's too).
const OMEGA: f32 = omega_for_settle(0.150);
/// Closer than this (px) is there.
const PRECISION: f32 = 0.25;
/// A press moved less than this (px) is a click, not a drag.
pub const THRESHOLD: f32 = 4.0;

/// A tile held: the rail's tiles (desk ids, top to bottom) as they were when it was lifted, its
/// place among them, and the pointer's height then and now.
#[derive(Clone, Debug, PartialEq)]
pub struct Drag {
    pub ids: Vec<u64>,
    pub from: usize,
    start: f32,
    y: f32,
}

impl Drag {
    pub fn new(ids: Vec<u64>, from: usize, y: f32) -> Self {
        Drag {
            ids,
            from,
            start: y,
            y,
        }
    }

    pub fn point_at(&mut self, y: f32) {
        self.y = y;
    }

    /// How far the tile is from its place.
    pub fn dy(&self) -> f32 {
        self.y - self.start
    }

    /// Whether it went far enough to be a drag (else a release is a click).
    pub fn moved(&self) -> bool {
        self.dy().abs() >= THRESHOLD
    }

    /// The place it lands on, tiles `step` apart.
    pub fn to(&self, step: f32) -> usize {
        let at = self.from as f32 + self.dy() / step;
        (at.round().max(0.0) as usize).min(self.ids.len().saturating_sub(1))
    }

    /// Where the tile at place `i` rests while this one is held: one step up or down to make
    /// room, or its own place.
    pub fn room(&self, i: usize, step: f32) -> f32 {
        let to = self.to(step);
        match i {
            _ if i == self.from => self.dy(),
            _ if self.from < i && i <= to => -step,
            _ if to <= i && i < self.from => step,
            _ => 0.0,
        }
    }
}

/// Each tile's offset from its place, on a spring, by desk id.
#[derive(Default)]
pub struct RailGlide {
    tiles: HashMap<u64, (usize, Spring)>,
    at: Option<Instant>,
}

impl RailGlide {
    /// Aims the tiles (desk ids, top to bottom, `step` apart) at their places, `drag` making
    /// room; a tile whose place changed keeps where it is drawn and glides from there; a new one
    /// starts in place. The held tile follows the pointer. True while anything moves.
    pub fn aim(&mut self, ids: &[u64], drag: Option<&Drag>, step: f32, now: Instant) -> bool {
        let spring = |v| Spring::new(v, OMEGA).with_precision(PRECISION);
        self.tiles.retain(|id, _| ids.contains(id));
        let dt = self
            .at
            .map_or(0.0, |t| (now - t).as_secs_f32())
            .min(1.0 / 30.0);
        let mut moving = false;
        for (i, id) in ids.iter().enumerate() {
            let held = drag.filter(|d| d.ids.get(d.from) == Some(id));
            let target = drag.map_or(0.0, |d| d.room(i, step));
            let (place, s) = self.tiles.entry(*id).or_insert((i, spring(0.0)));
            if *place != i {
                s.shift((*place as f32 - i as f32) * step);
                *place = i;
            }
            if held.is_some() {
                *s = spring(target);
                continue;
            }
            s.retarget(target);
            moving |= s.step(dt);
        }
        self.at = moving.then_some(now);
        moving
    }

    /// Where tile `id` is drawn, from its place.
    pub fn offset(&self, id: u64) -> f32 {
        self.tiles.get(&id).map_or(0.0, |(_, s)| s.pos())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    const STEP: f32 = 40.0;

    #[test]
    fn a_held_tile_lands_where_it_is_let_go_and_the_others_make_room() {
        let mut d = Drag::new(vec![10, 11, 12, 13], 1, 100.0);
        d.point_at(102.0);
        assert!(!d.moved(), "a small move is a click");
        d.point_at(100.0 + 1.6 * STEP);
        assert_eq!(d.to(STEP), 3);
        assert_eq!(
            (0..4).map(|i| d.room(i, STEP)).collect::<Vec<_>>(),
            [0.0, 1.6 * STEP, -STEP, -STEP]
        );
        d.point_at(100.0 - 9.0 * STEP);
        assert_eq!((d.to(STEP), d.room(0, STEP)), (0, STEP), "the top");
        d.point_at(100.0 + 9.0 * STEP);
        assert_eq!(d.to(STEP), 3, "the foot");
    }

    #[test]
    fn a_moved_tile_glides_from_where_it_was_drawn() {
        let mut g = RailGlide::default();
        let t0 = Instant::now();
        assert!(!g.aim(&[1, 2, 3], None, STEP, t0));
        assert!(g.aim(&[3, 1, 2], None, STEP, t0), "3 came up from the foot");
        assert_eq!(
            (g.offset(3), g.offset(1), g.offset(2)),
            (2.0 * STEP, -STEP, -STEP)
        );
        let mut t = t0;
        while g.aim(&[3, 1, 2], None, STEP, t) {
            t += Duration::from_millis(8);
            assert!(t - t0 < Duration::from_secs(1), "it settles");
        }
        assert_eq!(g.offset(3), 0.0);
    }

    #[test]
    fn a_tile_let_go_glides_back_from_the_pointer() {
        let mut g = RailGlide::default();
        let t0 = Instant::now();
        let mut d = Drag::new(vec![1, 2], 0, 0.0);
        d.point_at(15.0);
        g.aim(&[1, 2], Some(&d), STEP, t0);
        assert_eq!(g.offset(1), 15.0, "held: under the pointer");
        assert!(g.aim(&[1, 2], None, STEP, t0 + Duration::from_millis(8)));
        assert!(g.aim(&[1, 2], None, STEP, t0 + Duration::from_millis(16)));
        assert!(g.offset(1) < 15.0 && g.offset(1) > 0.0, "on its way back");
    }
}
