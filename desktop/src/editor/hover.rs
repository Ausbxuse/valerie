//! The diagnostic hover's rules (no gpui; iter-864's markdown/hover.rs): the card shows at once for the underlined range under the pointer, stays while the pointer is on it or in the card, and 150 ms after it leaves both (crossing the gap, a slip off the edge); typing or a scroll takes it away. Also where the card goes by its word.

use std::time::{Duration, Instant};

/// The card stays this long after the pointer leaves its word and the card.
pub const GRACE: Duration = Duration::from_millis(150);

/// Where the pointer is: on the range `K`, in the shown card, or elsewhere.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ptr<K> {
    On(K),
    Card,
    Off,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Hover<K> {
    #[default]
    Idle,
    Shown(K),
    /// Shown, the pointer gone since then.
    Grace(K, Instant),
}

impl<K: Copy + PartialEq> Hover<K> {
    /// The range whose card shows.
    pub fn shown(&self) -> Option<K> {
        match *self {
            Hover::Shown(k) | Hover::Grace(k, _) => Some(k),
            Hover::Idle => None,
        }
    }

    /// The pointer moved to `p`; true when what shows changed.
    pub fn pointer(&mut self, p: Ptr<K>, now: Instant) -> bool {
        let before = self.shown();
        *self = match (*self, p) {
            (_, Ptr::On(k)) => Hover::Shown(k),
            (Hover::Shown(k) | Hover::Grace(k, _), Ptr::Card) => Hover::Shown(k),
            (Hover::Shown(k), Ptr::Off) => Hover::Grace(k, now),
            (h @ Hover::Grace(..), Ptr::Off) => h,
            (Hover::Idle, _) => Hover::Idle,
        };
        self.shown() != before
    }

    /// When the grace ends.
    pub fn due(&self) -> Option<Instant> {
        match *self {
            Hover::Grace(_, t) => Some(t + GRACE),
            _ => None,
        }
    }

    /// Ends the grace if it is due; true when the card went.
    pub fn tick(&mut self, now: Instant) -> bool {
        let gone = self.due().is_some_and(|d| now >= d);
        if gone {
            *self = Hover::Idle;
        }
        gone
    }

    /// Typing, a scroll: gone at once; true when it was shown.
    pub fn dismiss(&mut self) -> bool {
        std::mem::take(self).shown().is_some()
    }
}

/// The card's top by a word whose row spans `top..bottom`: just below it, above when below has
/// no room for `h` before `floor`.
pub fn place(top: f32, bottom: f32, h: f32, gap: f32, floor: f32) -> (bool, f32) {
    let below = bottom + gap;
    if below + h <= floor || top - gap - h < 0.0 {
        return (true, below);
    }
    (false, top - gap)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_at_once_and_stays_through_the_grace_into_the_card() {
        let t = Instant::now();
        let mut h: Hover<u32> = Hover::Idle;
        assert!(h.pointer(Ptr::On(1), t));
        assert!(!h.pointer(Ptr::Off, t) && h.due() == Some(t + GRACE));
        assert!(!h.pointer(Ptr::Card, t + GRACE / 2));
        assert_eq!(h, Hover::Shown(1));
        h.pointer(Ptr::Off, t);
        assert!(!h.tick(t + GRACE / 2));
        assert!(h.tick(t + GRACE));
        assert_eq!(h.shown(), None);
        assert!(
            !h.pointer(Ptr::Card, t),
            "the card can't be entered once gone"
        );
    }

    #[test]
    fn another_range_takes_over_and_typing_dismisses() {
        let t = Instant::now();
        let mut h = Hover::Shown(1);
        assert!(h.pointer(Ptr::On(2), t));
        assert!(h.dismiss());
        assert!(!h.dismiss());
    }

    #[test]
    fn the_card_goes_below_unless_there_is_no_room() {
        assert_eq!(place(100.0, 120.0, 50.0, 3.0, 500.0), (true, 123.0));
        assert_eq!(place(400.0, 420.0, 100.0, 3.0, 500.0), (false, 397.0));
        assert_eq!(place(10.0, 30.0, 100.0, 3.0, 100.0), (true, 33.0));
    }
}
