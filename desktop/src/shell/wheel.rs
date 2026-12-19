//! Alt with the wheel or a vertical touchpad swipe steps through the windows (iter-864 swipe.rs;
//! its sideways two-finger column swipe stays off, as the user had it): the rule, and the stage's
//! capture-phase hook that runs it before the columns scroll.

use std::time::{Duration, Instant};

use gpui::{
    Bounds, Context, DispatchPhase, EntityId, Pixels, Point, ScrollDelta, ScrollWheelEvent, Window,
    canvas, prelude::*, px,
};

use super::strip::Placed;
use super::view::Shell;
use crate::theme::size;

/// A pause this long ends a gesture (a touchpad sends no end on some drivers).
const GAP: Duration = Duration::from_millis(250);
/// Touchpad px a vertical Alt swipe needs before it switches the window.
const WINDOW_PX: f32 = 80.0;
/// Wheel notches switch at most this often (one flick, one switch).
const NOTCH_EVERY: Duration = Duration::from_millis(150);

/// What the stage does with one scroll event.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Take {
    /// The columns do not get it.
    pub claim: bool,
    /// The next window (1) or the one before (-1).
    pub step: Option<i32>,
}

#[derive(Default)]
pub struct Wheel {
    dy: f32,
    last: Option<Instant>,
    fired: bool,
    notch: Option<Instant>,
}

impl Wheel {
    /// One scroll: `dx`, `dy` in px (`lines`: wheel notches), Alt held, the gesture ended.
    pub fn scroll(
        &mut self,
        (dx, dy): (f32, f32),
        lines: bool,
        alt: bool,
        ended: bool,
        now: Instant,
    ) -> Take {
        if self.last.is_none_or(|t| now.duration_since(t) > GAP) {
            self.dy = 0.0;
            self.fired = false;
        }
        self.last = (!ended).then_some(now);
        if !alt || dy.abs() < dx.abs() {
            return Take {
                claim: false,
                step: None,
            };
        }
        let down = |d: f32| if d > 0.0 { -1 } else { 1 };
        let mut step = None;
        if lines {
            if dy.abs() >= 0.5
                && self
                    .notch
                    .is_none_or(|t| now.duration_since(t) >= NOTCH_EVERY)
            {
                self.notch = Some(now);
                step = Some(down(dy));
            }
        } else {
            self.dy += dy;
            if !self.fired && self.dy.abs() >= WINDOW_PX {
                self.fired = true;
                step = Some(down(self.dy));
            }
        }
        Take { claim: true, step }
    }
}

impl Shell {
    /// The stage's wheel hook: over the stage, in the capture phase, before the columns' own.
    pub(super) fn wheel_canvas(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.weak_entity();
        let hook = move |bounds: Bounds<Pixels>, _, window: &mut Window, _: &mut gpui::App| {
            window.on_mouse_event(move |ev: &ScrollWheelEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                let ours = |this: &mut Self, cx: &mut Context<Self>| this.on_wheel(ev, window, cx);
                let in_stage = bounds.contains(&ev.position);
                let claimed = in_stage && me.update(cx, ours).unwrap_or(false);
                if claimed {
                    cx.stop_propagation();
                    return;
                }
                let over = me.update(cx, |this, _| this.sheet_at(ev.position - bounds.origin));
                crate::still::scrolled(over.ok().flatten().unwrap_or(me.entity_id()), "wheel");
            });
        };
        canvas(|_, _, _| {}, hook).absolute().size_full()
    }

    /// The column under the pointer `at` in the stage (none: an overlay, the rail, a panel).
    fn sheet_at(&self, at: Point<Pixels>) -> Option<EntityId> {
        if self.overlay.is_some() {
            return None;
        }
        let x = at.x / px(1.0) - size::STRIP_GAP();
        let y = at.y / px(1.0) / self.stage.1.max(1.0);
        let here = |p: &&Placed| (p.x..p.x + p.w).contains(&x) && (p.y[0]..=p.y[1]).contains(&y);
        let id = self.placed.iter().find(here)?.id;
        Some(self.sheets.iter().find(|s| s.id == id)?.sheet.id())
    }

    fn on_wheel(
        &mut self,
        ev: &ScrollWheelEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.overlay.is_some() {
            return false;
        }
        let (d, lines) = match ev.delta {
            ScrollDelta::Pixels(p) => ((f32::from(p.x), f32::from(p.y)), false),
            ScrollDelta::Lines(p) => ((p.x, p.y), true),
        };
        let ended = matches!(ev.touch_phase, gpui::TouchPhase::Ended);
        let take = self
            .wheel
            .scroll(d, lines, ev.modifiers.alt, ended, Instant::now());
        if let Some(step) = take.step {
            let to = self.desks.at() as i32 + step;
            // the windows have ends: no wrap
            if to >= 0 && (to as usize) < self.desks.list().len() {
                self.go_desk(to as usize, window, cx);
            }
        }
        take.claim
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alt_and_the_wheel_or_a_vertical_swipe_step_windows() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut s = Wheel::default();
        let next = Take {
            claim: true,
            step: Some(1),
        };
        assert_eq!(
            s.scroll((0.0, -1.0), true, true, false, ms(0)),
            next,
            "wheel down: the next"
        );
        let held = Take {
            claim: true,
            step: None,
        };
        assert_eq!(
            s.scroll((0.0, -1.0), true, true, false, ms(50)),
            held,
            "not faster than NOTCH_EVERY"
        );
        assert_eq!(
            s.scroll((0.0, 1.0), true, true, false, ms(300)).step,
            Some(-1)
        );
        let mut p = Wheel::default();
        assert_eq!(p.scroll((0.0, 50.0), false, true, false, ms(0)).step, None);
        assert_eq!(
            p.scroll((0.0, 50.0), false, true, false, ms(10)).step,
            Some(-1)
        );
        assert_eq!(
            p.scroll((0.0, 300.0), false, true, false, ms(20)).step,
            None,
            "once per gesture"
        );
        p.scroll((0.0, 0.0), false, true, true, ms(30));
        assert_eq!(
            p.scroll((0.0, -90.0), false, true, false, ms(40)).step,
            Some(1),
            "a new gesture"
        );
    }

    #[test]
    fn without_alt_or_sideways_the_scroll_is_the_columns() {
        let t = Instant::now();
        let mut s = Wheel::default();
        let none = Take {
            claim: false,
            step: None,
        };
        for i in 0..10 {
            let at = t + Duration::from_millis(i * 10);
            assert_eq!(s.scroll((0.0, -30.0), false, false, false, at), none);
            assert_eq!(s.scroll((-80.0, 0.0), false, true, false, at), none);
        }
    }
}
