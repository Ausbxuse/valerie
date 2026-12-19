//! Critically damped springs that stop, as iter-864's `motion` crate: exact closed-form steps,
//! frame-rate independent, at rest (no more frames) once within their precision; the app's time
//! for animations (`VALERIE_SLOW_MOTION=10` runs every one ten times slower, to capture frames);
//! reduced motion (`reduced_motion` in config.toml) makes every spring snap to its target.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

/// How many times slower every animation runs (`VALERIE_SLOW_MOTION`, read once; 1 normally).
pub fn slow() -> f32 {
    static SLOW: OnceLock<f32> = OnceLock::new();
    *SLOW.get_or_init(|| {
        let v = std::env::var("VALERIE_SLOW_MOTION").ok();
        v.and_then(|v| v.parse().ok())
            .filter(|f: &f32| *f > 0.0)
            .unwrap_or(1.0)
    })
}

/// Reduced motion as last read: 0 off, 1 on, 2 not read yet.
static REDUCED: AtomicU8 = AtomicU8::new(2);

/// Whether springs snap (`VALERIE_REDUCED_MOTION`, else config.toml's `reduced_motion`).
pub fn reduced() -> bool {
    match REDUCED.load(Ordering::Relaxed) {
        2 => reread(),
        v => v == 1,
    }
}

/// Reads reduced motion again (after a config change); its new value.
pub fn reread() -> bool {
    let env = std::env::var("VALERIE_REDUCED_MOTION").ok();
    let v = env.filter(|v| !v.trim().is_empty());
    let v = v.or_else(|| crate::config::raw("", "reduced_motion"));
    let on = v.is_some_and(|v| matches!(v.trim(), "1" | "true" | "on" | "yes"));
    REDUCED.store(u8::from(on), Ordering::Relaxed);
    on
}

/// An animation's length `d` as it runs (slowed by [`slow`]).
pub fn scaled(d: Duration) -> Duration {
    d.mul_f32(slow())
}

/// Where a looping animation `period` long is at `now` (0…1): a pure function of the time, so
/// every draw of it agrees.
pub fn phase(now: Instant, period: Duration) -> f32 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    let since = now.saturating_duration_since(*EPOCH.get_or_init(Instant::now));
    (since.as_secs_f32() / scaled(period).as_secs_f32()).fract()
}

/// How often the indeterminate marks (a running step's loader, the corner's working ring) move:
/// 30 a second, all on one clock. A tick redraws only the views that drew a mark (the rest of the
/// window replays its last frame, `still::tick`): rebuilding the whole window for a few moving
/// marks cost ~2 ms of CPU and the GPU's full window 30 times a second while an agent worked.
pub const MARK_FRAME: Duration = Duration::from_millis(33);

thread_local! {
    static MARK_DUE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// The views that drew a mark since the last tick.
    static MARKED: std::cell::RefCell<Vec<gpui::EntityId>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A mark that moves by the clock: drawn, its view is drawn again one `MARK_FRAME` later.
pub fn mark_clock() -> gpui::Canvas<()> {
    gpui::canvas(
        |_, window, cx| {
            crate::asks::note("clock:mark");
            on_clock(window.current_view(), window, cx)
        },
        |_, _, _, _| {},
    )
}

/// `view` is drawn again on the marks' next tick, one `MARK_FRAME` from the first view asking
/// (one timer however many ask, so all that move step together); none asking, or the window calm
/// (`calm`), nothing ticks.
pub fn on_clock(view: gpui::EntityId, window: &mut gpui::Window, cx: &mut gpui::App) {
    MARKED.with_borrow_mut(|m| {
        if !m.contains(&view) {
            m.push(view);
        }
    });
    if MARK_DUE.with(|d| d.replace(true)) {
        return;
    }
    window
        .spawn(cx, async move |cx| {
            cx.background_executor().timer(MARK_FRAME).await;
            MARK_DUE.with(|d| d.set(false));
            let views = MARKED.with_borrow_mut(std::mem::take);
            if crate::calm::calm() {
                return;
            }
            let _ = cx.update(|_, cx| {
                crate::still::tick();
                crate::asks::note("clock:tick");
                views.into_iter().for_each(|v| cx.notify(v));
            });
        })
        .detach();
}

/// (1 + ωt)·e^(−ωt) = 0.01 at ωt = this: a spring is 99 % of the way there at its settle time.
pub const SETTLE_FACTOR: f32 = 6.638_352;

/// The ω that settles (1 %) in `secs`.
pub const fn omega_for_settle(secs: f32) -> f32 {
    SETTLE_FACTOR / secs
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring {
    pos: f32,
    vel: f32,
    target: f32,
    omega: f32,
    precision: f32,
}

impl Spring {
    /// At rest at `pos`, moving with `omega` (rad/s) when retargeted; precision 0.1.
    pub fn new(pos: f32, omega: f32) -> Self {
        Spring {
            pos,
            vel: 0.0,
            target: pos,
            omega,
            precision: 0.1,
        }
    }

    /// Closer than `p` (and slower than 10·`p` a second) counts as there.
    pub fn with_precision(mut self, p: f32) -> Self {
        self.precision = p.abs();
        self
    }

    /// The same motion heading for `target` with stiffness `omega` (position and speed kept).
    pub fn toward(&self, target: f32, omega: f32) -> Spring {
        Spring {
            target,
            omega,
            ..*self
        }
    }

    /// The same motion `by` further along (what it moves over grew behind it).
    pub fn shift(&mut self, by: f32) {
        self.pos += by;
        self.target += by;
    }

    pub fn retarget(&mut self, target: f32) {
        self.target = target;
    }

    pub fn pos(&self) -> f32 {
        self.pos
    }

    pub fn moving(&self) -> bool {
        self.pos != self.target || self.vel != 0.0
    }

    /// Moves `dt` seconds on; true while it still moves.
    pub fn step(&mut self, dt: f32) -> bool {
        if reduced() {
            (self.pos, self.vel) = (self.target, 0.0);
            return false;
        }
        let dt = dt / slow();
        let off = self.pos - self.target;
        let e = (-self.omega * dt).exp();
        let k = self.vel + self.omega * off;
        self.pos = self.target + (off + k * dt) * e;
        self.vel = (self.vel - self.omega * k * dt) * e;
        let x = self.pos - self.target;
        if x.abs() < self.precision && self.vel.abs() < self.precision * 10.0 {
            self.pos = self.target;
            self.vel = 0.0;
        }
        self.moving()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settles_within_one_percent_at_its_time_without_overshoot() {
        for secs in [0.110, 0.150, 0.160] {
            let mut s = Spring::new(0.0, omega_for_settle(secs)).with_precision(1e-4);
            s.retarget(1.0);
            let (dt, mut t, mut at) = (1.0 / 240.0, 0.0f32, None);
            while s.step(dt) {
                t += dt;
                assert!(s.pos() <= 1.0, "no overshoot");
                if at.is_none() && s.pos() >= 0.99 {
                    at = Some(t);
                }
            }
            let at = at.unwrap();
            assert!((at - secs).abs() < 0.006, "{secs}: 99 % at {at}");
            assert_eq!(s.pos(), 1.0, "rests on its target");
        }
    }
}
