//! Code blocks pan sideways as iter-864's code_scroll: a sideways gesture over a block whose
//! lines overflow pans the block (never the thread), the gesture's axis kept once it has moved a
//! few px, so a swipe drifting up or down keeps panning and a scroll wobbling sideways keeps
//! scrolling the thread; Shift with the wheel pans by hand.
//!
//! A drag-selection that nears a block's left or right edge pans it, faster the further past
//! (iter-864 edge_speed).
//!
//! API: `AxisLock` and `edge_speed` (the rules, no gpui), `pan(id, child)` (a block's lines in
//! their scroller), `frame()` (a new frame of the thread), `edge_pan(at)` (a drag's step).

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    Div, IntoElement, Pixels, Point, ScrollHandle, ScrollWheelEvent, SharedString, Stateful,
    TouchPhase, div, point, prelude::*, px,
};

/// A pause this long ends a gesture (some touchpad drivers send no end).
const GAP: Duration = Duration::from_millis(120);
/// Touchpad px a gesture moves before its axis is locked.
const DECIDE_PX: f32 = 6.0;
/// Blocks whose scroll is kept; past it the map starts over (as iter-864's).
const KEPT: usize = 512;
/// The pointer this close to a block's edge (inside it) already pans it.
const EDGE_ZONE: f32 = 24.0;
/// Most px a frame a drag pans, and px a frame per px into the zone or past the edge.
const EDGE_MAX: f32 = 40.0;
const EDGE_GAIN: f32 = 0.5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}

/// One gesture's axis: whichever way it moved more once it has moved `DECIDE_PX`.
#[derive(Default)]
pub struct AxisLock {
    dx: f32,
    dy: f32,
    last: Option<Instant>,
    axis: Option<Axis>,
}

impl AxisLock {
    pub fn feed(&mut self, dx: f32, dy: f32, ended: bool, now: Instant) -> Axis {
        if self.last.is_none_or(|t| now.duration_since(t) > GAP) {
            *self = Self::default();
        }
        self.last = Some(now);
        self.dx += dx.abs();
        self.dy += dy.abs();
        let more = match self.dx > self.dy {
            true => Axis::Horizontal,
            false => Axis::Vertical,
        };
        if self.axis.is_none() && self.dx + self.dy >= DECIDE_PX {
            self.axis = Some(more);
        }
        let axis = self.axis.unwrap_or(more);
        if ended {
            *self = Self::default();
        }
        axis
    }
}

/// Px to pan this frame (< 0: toward the start) for a drag at `x` over a block from `lo` to
/// `hi`: nothing more than the zone inside, then in proportion to how far in or past, capped.
pub fn edge_speed(x: f32, lo: f32, hi: f32) -> f32 {
    let zone = EDGE_ZONE.min((hi - lo) / 3.0).max(0.0);
    let into = |d: f32| (d * EDGE_GAIN).min(EDGE_MAX);
    match x {
        x if x < lo + zone => -into(lo + zone - x),
        x if x > hi - zone => into(x - (hi - zone)),
        _ => 0.0,
    }
}

thread_local! {
    static LOCK: RefCell<AxisLock> = RefCell::new(AxisLock::default());
    /// Each block's scroll and the frame it was last drawn in.
    static SCROLLS: RefCell<HashMap<String, (ScrollHandle, u64)>> = RefCell::new(HashMap::new());
    static FRAME: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// A new frame of the thread: only blocks drawn in it take a drag's pan.
pub fn frame() {
    FRAME.set(FRAME.get() + 1);
}

/// Block `id`'s sideways scroll, kept across frames.
fn handle(id: &str) -> ScrollHandle {
    SCROLLS.with_borrow_mut(|m| {
        if m.len() > KEPT && !m.contains_key(id) {
            m.clear();
        }
        let kept = m.entry(id.to_owned()).or_default();
        kept.1 = FRAME.get();
        kept.0.clone()
    })
}

/// A drag held at `at`: pans the drawn block under it that overflows, when the pointer nears
/// or passes its side; true when one moved.
pub fn edge_pan(at: Point<Pixels>) -> bool {
    let now = FRAME.get();
    SCROLLS.with_borrow(|m| {
        let under = m.values().find(|(h, drawn)| {
            let b = h.bounds();
            *drawn == now && h.max_offset().x > px(0.0) && b.top() <= at.y && at.y < b.bottom()
        });
        let Some((h, _)) = under else {
            return false;
        };
        let b = h.bounds();
        let v = edge_speed(f32::from(at.x), f32::from(b.left()), f32::from(b.right()));
        let (off, max) = (h.offset(), f32::from(h.max_offset().x));
        let x = (f32::from(off.x) - v).clamp(-max, 0.0);
        h.set_offset(point(px(x), off.y));
        x != f32::from(off.x)
    })
}

/// `child` (a block's lines) in a box that pans sideways over what is wider than it.
pub fn pan(id: &str, child: impl IntoElement) -> Stateful<Div> {
    let scroll = handle(id);
    let wheel = scroll.clone();
    let mut el = div()
        .id(SharedString::from(format!("pan-{id}")))
        .flex()
        .overflow_x_scroll()
        .track_scroll(&scroll)
        .on_scroll_wheel(move |ev: &ScrollWheelEvent, window, cx| {
            let max = f32::from(wheel.max_offset().x);
            if max <= 0.0 {
                return;
            }
            let d = ev.delta.pixel_delta(window.line_height());
            let (mut dx, mut dy) = (f32::from(d.x), f32::from(d.y));
            let shift = ev.modifiers.shift && dx == 0.0;
            if shift {
                (dx, dy) = (dy, 0.0);
            }
            let ended = matches!(ev.touch_phase, TouchPhase::Ended);
            let axis = LOCK.with_borrow_mut(|l| l.feed(dx, dy, ended, Instant::now()));
            let off = wheel.offset();
            // gpui's own listener has moved the block by the event's x already
            match axis {
                Axis::Horizontal => {
                    if shift {
                        let x = (f32::from(off.x) + dx).clamp(-max, 0.0);
                        wheel.set_offset(point(px(x), off.y));
                        window.refresh();
                    }
                    cx.stop_propagation();
                }
                Axis::Vertical if d.x != px(0.0) => {
                    wheel.set_offset(point(off.x - d.x, off.y));
                }
                Axis::Vertical => {}
            }
        })
        .child(child);
    // a vertical wheel over the block stays the thread's (gpui would turn it sideways)
    el.style().restrict_scroll_to_axis = Some(true);
    el
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sideways_swipe_keeps_its_axis_though_it_drifts() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut l = AxisLock::default();
        assert_eq!(l.feed(-8.0, 1.0, false, ms(0)), Axis::Horizontal);
        for i in 1..6 {
            assert_eq!(l.feed(-1.0, 6.0, false, ms(i * 8)), Axis::Horizontal);
        }
        // a pause ends the gesture; the next one, up and down, is the thread's
        assert_eq!(l.feed(0.0, -9.0, false, ms(600)), Axis::Vertical);
        assert_eq!(l.feed(7.0, -2.0, false, ms(610)), Axis::Vertical);
    }

    #[test]
    fn a_drag_pans_faster_the_further_past_the_edge() {
        // a block from x 100 to 700
        assert_eq!(edge_speed(400.0, 100.0, 700.0), 0.0, "mid-block: still");
        assert_eq!(edge_speed(130.0, 100.0, 700.0), 0.0, "past the zone: still");
        let (near, past, far) = (
            edge_speed(110.0, 100.0, 700.0),
            edge_speed(90.0, 100.0, 700.0),
            edge_speed(0.0, 100.0, 700.0),
        );
        assert!(
            near < 0.0 && past < near && far < past,
            "{near} {past} {far}"
        );
        assert_eq!(far, -EDGE_MAX, "capped");
        assert!(edge_speed(710.0, 100.0, 700.0) > edge_speed(690.0, 100.0, 700.0));
    }

    #[test]
    fn the_end_of_a_gesture_frees_the_axis() {
        let t = Instant::now();
        let mut l = AxisLock::default();
        assert_eq!(l.feed(-20.0, 0.0, true, t), Axis::Horizontal);
        let next = t + Duration::from_millis(5);
        assert_eq!(l.feed(0.0, -20.0, false, next), Axis::Vertical);
    }
}
