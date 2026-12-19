//! valerie: a touchpad's scroll handed to the app at the display's rate, not the touchpad's.
//! Each delta is spread over 1.5x the touchpad's interval and the spreads add up; every frame
//! the window draws starts with one scroll event of what is due, so everything that scrolls
//! moves on every refresh, by the fingers' own speed whenever the deltas happen to come. 1:1 in
//! distance, never backwards, some 6 ms behind at 240 deltas a second. (iter-864 did this for
//! its conversation alone, scroll_anim.rs, and summed the events of a frame elsewhere under
//! `VALERIE_WHEEL_COALESCE`.)

use gpui::{Modifiers, Pixels, Point, ScrollDelta, ScrollWheelEvent, TouchPhase, point, px};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// A pause longer than this starts a new gesture, whose first delta is due at once.
const GAP: Duration = Duration::from_millis(50);
/// A delta's spread in s: 1.5x the longest of the last `SPAN` intervals, within these.
const MIN_SPREAD: f32 = 0.008;
const MAX_SPREAD: f32 = 0.025;
const SPAN: usize = 6;

#[derive(Default)]
pub(super) struct WheelRamp {
    parts: Vec<Part>,
    /// The last intervals between deltas, in s.
    every: VecDeque<f32>,
    last: Option<Instant>,
    /// Due but not handed over: a first delta, and what rounding to device pixels left.
    owed: (f32, f32),
    at: Point<Pixels>,
    modifiers: Modifiers,
}

/// One delta on its way in.
struct Part {
    from: Instant,
    delta: (f32, f32),
    over: f32,
    /// How much of it was handed over (0…1).
    done: f32,
}

impl WheelRamp {
    /// A delta came. The modifiers changed: what was still to come under the old ones is
    /// returned, to be handed over first.
    pub(super) fn push(
        &mut self,
        delta: Point<Pixels>,
        at: Point<Pixels>,
        modifiers: Modifiers,
        now: Instant,
    ) -> Option<ScrollWheelEvent> {
        let rest = (modifiers != self.modifiers).then(|| self.rest()).flatten();
        (self.at, self.modifiers) = (at, modifiers);
        let delta = (f32::from(delta.x), f32::from(delta.y));
        let gap = self.last.map(|t| now.saturating_duration_since(t));
        self.last = Some(now);
        let Some(gap) = gap.filter(|g| *g <= GAP) else {
            self.every.clear();
            self.owed = (self.owed.0 + delta.0, self.owed.1 + delta.1);
            return rest;
        };
        self.every.push_back(gap.as_secs_f32());
        if self.every.len() > SPAN {
            self.every.pop_front();
        }
        let longest = self.every.iter().copied().fold(0.0, f32::max);
        self.parts.push(Part {
            from: now,
            delta,
            over: (1.5 * longest).clamp(MIN_SPREAD, MAX_SPREAD),
            done: 0.0,
        });
        rest
    }

    /// The scroll due at the frame drawn at `now`, in whole device pixels (`scale` to a px).
    pub(super) fn step(&mut self, now: Instant, scale: f32) -> Option<ScrollWheelEvent> {
        let mut due = std::mem::take(&mut self.owed);
        self.parts.retain_mut(|p| {
            let at = now.saturating_duration_since(p.from).as_secs_f32() / p.over;
            let at = at.min(1.0);
            due.0 += p.delta.0 * (at - p.done);
            due.1 += p.delta.1 * (at - p.done);
            p.done = at;
            at < 1.0
        });
        let whole = |v: f32| (v * scale).round() / scale;
        let (x, y) = (whole(due.0), whole(due.1));
        self.owed = (due.0 - x, due.1 - y);
        self.event(x, y)
    }

    /// Deltas are still on their way in: a frame each refresh until they are.
    pub(super) fn live(&self) -> bool {
        !self.parts.is_empty()
    }

    /// Everything still to come, at once.
    fn rest(&mut self) -> Option<ScrollWheelEvent> {
        let (mut x, mut y) = std::mem::take(&mut self.owed);
        for p in self.parts.drain(..) {
            x += p.delta.0 * (1.0 - p.done);
            y += p.delta.1 * (1.0 - p.done);
        }
        self.event(x, y)
    }

    fn event(&self, x: f32, y: f32) -> Option<ScrollWheelEvent> {
        (x != 0.0 || y != 0.0).then(|| ScrollWheelEvent {
            position: self.at,
            delta: ScrollDelta::Pixels(point(px(x), px(y))),
            modifiers: self.modifiers,
            touch_phase: TouchPhase::Moved,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn y(ev: Option<ScrollWheelEvent>) -> f32 {
        match ev.map(|e| e.delta) {
            Some(ScrollDelta::Pixels(p)) => f32::from(p.y),
            _ => 0.0,
        }
    }

    fn push(r: &mut WheelRamp, dy: f32, now: Instant) {
        let here = Point::default();
        assert!(
            r.push(point(px(0.), px(dy)), here, Modifiers::default(), now)
                .is_none()
        );
    }

    #[test]
    fn a_slower_touchpad_still_moves_every_refresh_by_its_own_speed() {
        // 125 deltas a second of 8 px: 1000 px/s, 4.17 px a 240 Hz refresh
        let (t, mut r, mut k) = (Instant::now(), WheelRamp::default(), 0);
        let moves: Vec<f32> = (0..140)
            .map(|f| {
                let now = Duration::from_micros(4167) * f;
                while k < 60 && ms(8 * k) <= now {
                    push(&mut r, 8.0, t + ms(8 * k));
                    k += 1;
                }
                y(r.step(t + now, 2.0))
            })
            .collect();
        for (i, m) in moves[6..110].iter().enumerate() {
            assert!((2.5..=6.0).contains(m), "frame {i} moved {m}: {moves:?}");
        }
        assert!(
            (moves.iter().sum::<f32>() - 480.0).abs() < 0.5,
            "1:1 in distance"
        );
        assert!(!r.live());
    }

    #[test]
    fn a_first_delta_is_due_at_once_and_a_pause_starts_over() {
        let (t, mut r) = (Instant::now(), WheelRamp::default());
        push(&mut r, 10.0, t);
        assert_eq!(y(r.step(t, 2.0)), 10.0);
        push(&mut r, 10.0, t + ms(8));
        assert!(r.step(t + ms(8), 2.0).is_none() && r.live());
        assert_eq!(y(r.step(t + ms(14), 2.0)), 5.0, "half of its 12 ms");
        assert_eq!(y(r.step(t + ms(30), 2.0)), 5.0);
        assert!(!r.live());
        push(&mut r, -4.0, t + ms(200));
        assert_eq!(y(r.step(t + ms(200), 2.0)), -4.0);
    }

    #[test]
    fn parts_of_a_pixel_wait_for_the_next_frame() {
        let (t, mut r) = (Instant::now(), WheelRamp::default());
        push(&mut r, 0.3, t);
        assert!(r.step(t, 1.0).is_none());
        push(&mut r, 0.3, t + ms(60));
        assert_eq!(y(r.step(t + ms(60), 1.0)), 1.0);
    }

    #[test]
    fn a_modifier_pressed_mid_scroll_takes_nothing_of_the_scroll_before_it() {
        let (t, mut r) = (Instant::now(), WheelRamp::default());
        push(&mut r, 6.0, t);
        push(&mut r, 6.0, t + ms(8));
        let here = Point::default();
        let ctrl = Modifiers::control();
        let rest = r.push(point(px(0.), px(2.)), here, ctrl, t + ms(16));
        assert_eq!(
            rest.as_ref().map(|e| e.modifiers),
            Some(Modifiers::default())
        );
        assert_eq!(y(rest), 12.0);
        let last = r.step(t + ms(60), 1.0).unwrap();
        assert_eq!((last.modifiers, y(Some(last))), (ctrl, 2.0));
    }
}
