//! While one column scrolls, the rest of the window is drawn from its last frame instead of
//! being built again (iter-864 replayed every column that nothing had changed): building the
//! whole window cost more than a 240 Hz refresh. What changes by itself is still drawn afresh,
//! and settling refreshes the thread for mouse hit testing.
//!
//! A frame the shell heard of no change for (a terminal's new line, a clock's tick) keeps every
//! part too: gpui draws again only the view that was notified. Anything the shell hears of
//! (`changed`) makes the frame a real one, drawn afresh. A frame that only a clock asked for (a
//! turning mark, the shimmer: `mover`) is a pure tick; parts drawn as views of their own
//! (`mover::keep`) are kept through pure ticks by the frames' `era`, which only real frames and
//! frames of other changes move on.
//!
//! A scroll's frame keeps them too, unless what they draw from changed (`touched`), not only
//! moved (`only_moved`): the rows replay where the scroll moved them.
//!
//! API: `tick()` as such a clock notifies its own view; `changed()` as the shell is notified;
//! `touched()` as the view the kept parts draw from is notified, `only_moved()` before a scroll does;
//! `scrolled(view, site)` as the wheel or a glide moves it; `moving()`; `frame(gliding)` at the start of
//! the window's render; `era()`; `view(entity, style)`: an entity drawn, kept when it stands still.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::{AnyView, EntityId, StyleRefinement};

/// A scroll this long without a move is over. Wayland steps the wheel on every refresh
/// while it has input to deliver. Only the final settling frame needs a timer.
const OVER: Duration = Duration::from_millis(50);

/// What scrolls, and when it last moved.
#[derive(Clone, Copy, Default)]
struct Scroll(Option<(EntityId, Instant)>);

thread_local! {
    static SCROLL: Cell<Scroll> = const { Cell::new(Scroll(None)) };
    /// A clock asked for the next frame.
    static TICK: Cell<bool> = const { Cell::new(false) };
    /// The shell heard of a change since the last frame; and whether it had for this one.
    static CHANGED: Cell<bool> = const { Cell::new(false) };
    static REAL: Cell<bool> = const { Cell::new(true) };
    /// A change of the shell's was held back while a scroll was on.
    static HELD: Cell<bool> = const { Cell::new(false) };
    /// Real frames so far.
    static ERA: Cell<u64> = const { Cell::new(0) };
    /// What the kept parts draw from changed since the last frame (`touched`); the next notify
    /// of it is only a scroll's (`only_moved`).
    static TOUCHED: Cell<bool> = const { Cell::new(false) };
    static ONLY_MOVED: Cell<bool> = const { Cell::new(false) };
}

impl Scroll {
    fn at(self, now: Instant) -> Scroll {
        let fresh = |t: Instant| now.saturating_duration_since(t) < OVER;
        Scroll(self.0.filter(|(_, t)| fresh(*t)))
    }

    /// Whether `id` keeps its last frame: something else scrolls.
    fn keeps(self, id: EntityId) -> bool {
        self.0.is_some_and(|(moving, _)| moving != id)
    }
}

/// `id` (a column's view, or one over the columns) scrolls, as call site `site` says.
pub fn scrolled(id: EntityId, site: &'static str) {
    crate::asks::note(site);
    SCROLL.set(Scroll(Some((id, Instant::now()))));
}

/// Whether something scrolls now.
pub fn moving() -> bool {
    SCROLL.get().at(Instant::now()).0.is_some()
}

/// A clock is about to notify the view it moves: only that one is drawn afresh.
pub fn tick() {
    TICK.set(true);
}

/// The shell was notified: the next frame is a real one, whatever else asked for it.
pub fn changed() {
    crate::asks::note("shell:notified");
    CHANGED.set(true);
}

/// While a scroll is on, a change of the scrolling column's that the shell follows (each step of
/// the agent thread's own scroll) is held back: true then, and the shell takes it once the scroll
/// is over (`frame`). Each step otherwise ran the shell's follow-ups (~1 ms a frame).
pub fn hold() -> bool {
    let on = moving();
    if on {
        HELD.set(true);
    }
    on
}

/// A scroll is about to notify the view it moves: that notify changes nothing a kept part draws.
pub fn only_moved() {
    ONLY_MOVED.set(true);
}

/// The view the kept parts draw from (a thread's rows, its composer) was notified: unless only
/// its scroll moved it (`only_moved`), a scroll's frame draws them afresh too.
pub fn touched() {
    if !ONLY_MOVED.replace(false) {
        TOUCHED.set(true);
    }
}

/// Real frames so far: what is kept through pure ticks (`mover::keep`) is drawn again when it moves.
pub fn era() -> u64 {
    ERA.get()
}

/// Whether a frame asked for by a clock (`ticked`) and by a change of the shell's (`changed`)
/// is a pure tick.
fn pure(ticked: bool, changed: bool) -> bool {
    ticked && !changed
}

/// Reuse rows and headers through clock ticks and position-only frames.
/// A change to their content during motion always wins, even on a tick.
fn new_era(ticked: bool, changed: bool, moving: bool, touched: bool) -> bool {
    if moving {
        changed || touched
    } else {
        !pure(ticked, changed)
    }
}

/// Time until the last movement settles, if a settling frame is still due.
pub fn remaining() -> Option<Duration> {
    SCROLL
        .get()
        .0
        .map(|(_, at)| OVER.saturating_sub(at.elapsed()))
}

/// True on the first frame after a scroll that deferred a thread notification.
pub fn frame(gliding: bool) -> bool {
    let changed = CHANGED.replace(false);
    REAL.set(changed);
    let scroll = SCROLL.get().at(Instant::now());
    SCROLL.set(scroll);
    let touched = TOUCHED.replace(false);
    ONLY_MOVED.set(false);
    if new_era(
        TICK.replace(false),
        changed,
        gliding || scroll.0.is_some(),
        touched,
    ) {
        ERA.set(ERA.get() + 1);
    }
    if scroll.0.is_some() {
        return false;
    }
    let held = HELD.replace(false);
    if held {
        crate::asks::note("still:held");
    }
    held
}

/// `view` drawn in `style` (its size): last frame's drawing unless it was notified, or the shell
/// changed while nothing else scrolls.
pub fn view(view: impl Into<AnyView>, style: StyleRefinement) -> AnyView {
    let view = view.into();
    match !REAL.get() || SCROLL.get().keeps(view.entity_id()) {
        true => view.cached(style),
        false => view,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_but_the_scrolling_column_stand_still_until_it_rests() {
        let [thread, term] = [1, 2].map(EntityId::from);
        let t = Instant::now();
        assert!(!Scroll(None).keeps(term), "nothing scrolls: all drawn");
        let on = Scroll(Some((thread, t)));
        assert!(on.keeps(term) && !on.keeps(thread));
        assert!(on.at(t + OVER / 2).keeps(term));
        assert!(!on.at(t + OVER).keeps(term), "over: all drawn again");
    }

    #[test]
    fn a_tick_is_pure_unless_the_shell_heard_of_a_change() {
        assert!(pure(true, false), "only a clock: the rest kept");
        assert!(!pure(true, true), "a change with it: all drawn");
        assert!(!pure(false, false) && !pure(false, true));
    }

    #[test]
    fn a_column_glide_reuses_content_without_starting_a_scroll() {
        changed();
        frame(false);
        let start = era();
        for _ in 0..36 {
            assert!(!frame(true));
            assert_eq!(era(), start);
            assert!(!REAL.get());
        }
        assert_eq!(remaining(), None);
        assert!(!hold(), "live column updates still reach the shell");
        tick();
        touched();
        frame(true);
        assert_eq!(era(), start + 1, "new content during the glide");
        changed();
        frame(false);
        assert!(REAL.get(), "fresh hit areas at rest");
        assert_eq!(era(), start + 2);
    }

    #[test]
    fn a_scroll_keeps_the_era_until_what_it_shows_changes() {
        assert!(
            !new_era(false, false, true, false),
            "only moved: rows replayed"
        );
        assert!(
            new_era(false, false, true, true),
            "its rows changed: drawn afresh"
        );
        assert!(new_era(false, true, true, false), "the shell changed");
        assert!(new_era(false, false, false, false), "at rest: drawn afresh");
        assert!(!new_era(true, false, false, true), "a pure tick");
    }
}
