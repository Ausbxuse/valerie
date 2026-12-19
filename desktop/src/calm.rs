//! iter-864's calm rule (core spin.rs): a window unfocused with no input to it for 5 s is
//! unattended, and nothing indeterminate moves in it (the marks' clock and the shimmer stop) until
//! focus or input comes back. A focused window nobody touches for a minute is calm too: the user
//! is away, and its clocks redrawing at 30 fps cost 65 % of a core on desk (not in iter-864). A
//! hidden window is calm already: its clocks are re-armed by its frames, and the compositor sends
//! it none.
//!
//! API: `frame(window)` at the start of the window's render; `calm()` as a clock is due;
//! `hooks()` once in the window, so input to it (a move, a wheel, a press) wakes it;
//! `keys(cx)` once, so a key does too.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{
    App, Canvas, DispatchPhase, MouseDownEvent, MouseMoveEvent, ScrollWheelEvent, Window, canvas,
};

/// Unfocused with no input this long, the window is calm (iter-864's `CALM_AFTER`).
pub const CALM_AFTER: Duration = Duration::from_secs(5);

/// Focused with no input this long, the window is calm: nobody is at the machine.
pub const IDLE_AFTER: Duration = Duration::from_secs(60);

thread_local! {
    /// Since when the window is unattended (unfocused, and no input since); None while focused.
    static AWAY: Cell<Option<Instant>> = const { Cell::new(None) };
    /// The last input to the window (its first frame until there is one).
    static INPUT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// A clock found the window calm and stopped.
    static STOPPED: Cell<bool> = const { Cell::new(false) };
}

/// Whether a window unattended since `away`, last touched at `input`, is calm at `now`.
fn calm_at(away: Option<Instant>, input: Option<Instant>, now: Instant) -> bool {
    let since = |t: Instant| now.saturating_duration_since(t);
    away.is_some_and(|t| since(t) >= CALM_AFTER) || input.is_some_and(|t| since(t) >= IDLE_AFTER)
}

/// The window starts a frame: focused, it is attended; unfocused, from now on unless it was already.
pub fn frame(window: &Window) {
    if INPUT.get().is_none() {
        INPUT.set(Some(Instant::now()));
    }
    if window.is_window_active() {
        AWAY.set(None);
    } else if AWAY.get().is_none() {
        AWAY.set(Some(Instant::now()));
    }
}

/// Whether the window is calm now, asked by what draws rather than by a clock (no side effect):
/// a value then shows as it is, with no transition waiting for frames that won't come.
pub fn quiet() -> bool {
    calm_at(AWAY.get(), INPUT.get(), Instant::now())
}

/// Whether a clock due now stays still (it then asks for no frame).
pub fn calm() -> bool {
    let calm = calm_at(AWAY.get(), INPUT.get(), Instant::now());
    if calm {
        STOPPED.set(true);
    }
    calm
}

/// Whether the window was focused, or had input, within `within` (the machine is in use).
pub fn attended_within(within: Duration) -> bool {
    AWAY.get().is_none_or(|t| t.elapsed() < within)
}

/// Input reached the window: it is attended again, and drawn afresh if a clock had stopped.
fn touched(window: &mut Window) {
    let now = Instant::now();
    INPUT.set(Some(now));
    if AWAY.get().is_some() {
        AWAY.set(Some(now));
    }
    if STOPPED.replace(false) {
        window.refresh();
    }
}

/// The window's input hooks: a pointer move, a wheel or a press wakes it.
pub fn hooks() -> Canvas<()> {
    canvas(
        |_, _, _| {},
        |_, _, window, _| {
            let on = |phase: DispatchPhase, window: &mut Window| {
                if phase == DispatchPhase::Capture {
                    touched(window);
                }
            };
            window.on_mouse_event(move |_: &MouseMoveEvent, phase, window, _| on(phase, window));
            window.on_mouse_event(move |_: &ScrollWheelEvent, phase, window, _| on(phase, window));
            window.on_mouse_event(move |_: &MouseDownEvent, phase, window, _| on(phase, window));
        },
    )
}

/// A key anywhere in the app wakes it, wherever the focus is.
pub fn keys(cx: &mut App) {
    cx.observe_keystrokes(|_, window, _| touched(window))
        .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calm_five_seconds_after_the_last_input_or_focus() {
        let t = Instant::now();
        assert!(
            !calm_at(None, Some(t), t + CALM_AFTER * 2),
            "focused and touched: moving"
        );
        assert!(!calm_at(Some(t), Some(t), t + CALM_AFTER / 2));
        assert!(calm_at(Some(t), Some(t), t + CALM_AFTER));
    }

    #[test]
    fn a_focused_window_nobody_touches_for_a_minute_is_calm() {
        let t = Instant::now();
        assert!(
            !calm_at(None, Some(t), t + IDLE_AFTER / 2),
            "read for half a minute: still moves"
        );
        assert!(
            calm_at(None, Some(t), t + IDLE_AFTER),
            "away a minute: the clocks stop"
        );
        assert!(
            !calm_at(None, None, t + IDLE_AFTER * 9),
            "before its first frame: moving"
        );
    }
}
