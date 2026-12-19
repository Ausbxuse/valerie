//! The thread's key scrolls glide as iter-864's `Scroller`: j/k, Ctrl-d/u/f/b/e/y, PageUp/Down, gg/G move a target and the view follows on a critically damped spring (150 ms); a press mid-glide adds to the target (three quick Ctrl-d scroll three half-pages).
//!
//! API: `Glide::by(known, by)`, `to(known, y)`, `frame(known, same, now) -> Option<f32>`,
//! `ends_at_bottom()`; `Known`: how much of the thread is measured around the view. Pure: the
//! view reads the list's top and sets what `frame` returns.

use std::time::Instant;

use crate::motion::{Spring, omega_for_settle};

/// iter-864's SCROLL_OMEGA: a scroll settles in 150 ms.
const OMEGA: f32 = omega_for_settle(0.150);
/// A frame longer than this (the window slept) steps as this long.
const MAX_DT: f32 = 0.05;

/// The list measures rows this far past the view on each side (its overdraw): an end nearer
/// than this is the thread's, one further off only the last row measured so far.
pub const MEASURED: f32 = 1000.0;

/// The view's top and the farthest it goes, in px down from the first row measured.
#[derive(Clone, Copy, Debug)]
pub struct Known {
    pub top: f32,
    pub max: f32,
}

impl Known {
    /// `y` within the thread's ends, as far as they are known.
    fn clamp(&self, y: f32) -> f32 {
        let y = if self.top < MEASURED { y.max(0.0) } else { y };
        if self.max - self.top < MEASURED {
            y.min(self.max.max(0.0))
        } else {
            y
        }
    }
}

#[derive(Default)]
pub struct Glide {
    /// The moving top and its target while it glides.
    run: Option<Run>,
    /// The row at the view's top as the last frame set it, and how far into it.
    pub at: (usize, f32),
    /// The view just jumped: the rows there have no height until the list lays them out.
    pub jumped: bool,
}

struct Run {
    spring: Spring,
    target: f32,
    max: f32,
    /// The top the last frame set: a top moved since (the wheel, a drag) ends the glide.
    set: f32,
    last: Instant,
}

impl Glide {
    /// Glides `by` px on from the target (from the view's top when at rest).
    pub fn by(&mut self, known: Known, by: f32, now: Instant) {
        let from = self.run.as_ref().map_or(known.top, |r| r.target);
        self.to(known, from + by, now);
    }

    /// Glides to `y` from where the view is, within the thread.
    pub fn to(&mut self, known: Known, y: f32, now: Instant) {
        let target = known.clamp(y);
        let run = self.run.get_or_insert_with(|| Run {
            spring: Spring::new(known.top, OMEGA).with_precision(0.25),
            target,
            max: known.max,
            set: known.top,
            last: now,
        });
        run.target = target;
        run.max = known.max;
        run.spring.retarget(target);
    }

    /// The top to draw at `now`, the view being at `known`; None at rest, or when something else
    /// moved the view since the last frame (the glide then stops where it is). A top that moved
    /// with the `same` row at it did so as rows above were measured: the glide moves along.
    pub fn frame(&mut self, known: Known, same: bool, now: Instant) -> Option<f32> {
        let run = self.run.as_mut()?;
        let grown = known.top - run.set;
        if same {
            run.spring.shift(grown);
            run.target += grown;
        } else if grown.abs() > 1.0 {
            self.run = None;
            return None;
        }
        run.max = known.max;
        run.target = known.clamp(run.target);
        run.spring.retarget(run.target);
        let dt = now.saturating_duration_since(run.last).as_secs_f32();
        run.last = now;
        let moving = run.spring.step(dt.min(MAX_DT));
        let y = run.spring.pos().clamp(0.0, run.max.max(0.0));
        run.set = y;
        if !moving {
            self.run = None;
        }
        Some(y)
    }

    /// Whether a glide runs.
    pub fn moving(&self) -> bool {
        self.run.is_some()
    }

    /// Whether the glide heads for the scroll's end (G: it follows new rows once there).
    pub fn ends_at_bottom(&self) -> bool {
        self.run.as_ref().is_some_and(|r| r.target >= r.max - 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn at(top: f32, max: f32) -> Known {
        Known { top, max }
    }

    /// Frames every 1/120 s from `t`, the view drawn where each one says; the tops drawn.
    fn run(g: &mut Glide, mut top: f32, max: f32, t: Instant) -> Vec<f32> {
        let mut out = Vec::new();
        for i in 1..200 {
            let now = t + Duration::from_secs_f32(i as f32 / 120.0);
            let Some(y) = g.frame(at(top, max), true, now) else {
                break;
            };
            top = y;
            out.push(y);
        }
        out
    }

    #[test]
    fn a_page_glides_down_in_about_150_ms_never_past_it() {
        let (mut g, t) = (Glide::default(), Instant::now());
        g.by(at(100.0, 10_000.0), 400.0, t);
        let tops = run(&mut g, 100.0, 10_000.0, t);
        assert!(tops.windows(2).all(|w| w[1] >= w[0]), "{tops:?}");
        assert_eq!(*tops.last().unwrap(), 500.0);
        let at99 = tops.iter().position(|y| *y >= 496.0).unwrap() + 1;
        assert!((16..=20).contains(&at99), "99 % at frame {at99}");
        assert!(!g.moving());
    }

    #[test]
    fn presses_mid_glide_add_up_and_clamp_to_the_ends() {
        let (mut g, t) = (Glide::default(), Instant::now());
        g.by(at(0.0, 700.0), 300.0, t);
        let t = t + Duration::from_millis(8);
        let y = g.frame(at(0.0, 700.0), true, t).unwrap();
        g.by(at(y, 700.0), 300.0, t);
        g.by(at(y, 700.0), 300.0, t);
        assert!(g.ends_at_bottom());
        assert_eq!(*run(&mut g, y, 700.0, t).last().unwrap(), 700.0);
        g.to(at(700.0, 700.0), -50.0, t);
        assert!(!g.ends_at_bottom());
    }

    #[test]
    fn rows_measured_above_move_the_glide_along() {
        let (mut g, t) = (Glide::default(), Instant::now());
        // three pages up with 1200 px measured above: further than is known
        for _ in 0..3 {
            g.by(at(1200.0, 9000.0), -800.0, t);
        }
        let (mut top, mut max, mut above) = (1200.0, 9000.0, 5000.0);
        let mut from_first = 0.0;
        for i in 1..200 {
            // the list keeps 1000 px measured above the view while the thread has them
            let more = (MEASURED - top).clamp(0.0, above);
            (top, max, above) = (top + more, max + more, above - more);
            let now = t + Duration::from_secs_f32(i as f32 / 120.0);
            let Some(y) = g.frame(at(top, max), true, now) else {
                break;
            };
            top = y;
            from_first = y + above;
        }
        assert!((from_first - (6200.0 - 2400.0)).abs() < 0.5, "{from_first}");
    }

    #[test]
    fn the_wheel_moving_the_view_ends_the_glide() {
        let (mut g, t) = (Glide::default(), Instant::now());
        g.by(at(0.0, 10_000.0), 400.0, t);
        let t = t + Duration::from_millis(8);
        let y = g.frame(at(0.0, 10_000.0), true, t).unwrap();
        assert_eq!(g.frame(at(y + 40.0, 10_000.0), false, t), None);
        assert!(!g.moving());
    }
}
