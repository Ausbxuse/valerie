//! The corner's values ease to a new reading as iter-864's: the rings over 450 ms, the battery's
//! fill over 600 ms, a number's changed digits roll up over 260 ms, on the mockup's ease-out
//! (cubic-bezier(.2, .8, .2, 1)); the first reading stands still. Where each value is now is read
//! off the clock: who draws them draws again on the marks' clock (`motion::on_clock`, 30 a second as
//! iter-864's `ANIM_FRAME`) while `moving()` (shell/parts.rs), not
//! on every refresh, which redrew the window 240 times a second for a digit.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{Div, ParentElement, Styled, div, px};

use crate::agentterm::flip::ease;
use crate::motion::scaled;

/// iter-864's ring tween.
pub const RING: Duration = Duration::from_millis(450);
/// iter-864's battery fill tween.
pub const FILL: Duration = Duration::from_millis(600);
/// iter-864's digit roll.
pub const ROLL: Duration = Duration::from_millis(260);
/// How far below its place a rolling digit starts, in ems (iter-864's 0.7).
const RISE: f32 = 0.7;

/// A value's last change, from one reading to the next, and when (none: its first reading).
struct Change<T> {
    from: T,
    to: T,
    at: Option<Instant>,
}

impl<T: Clone + PartialEq> Change<T> {
    fn first(v: T) -> Self {
        Change {
            from: v.clone(),
            to: v,
            at: None,
        }
    }

    /// It now reads `v`.
    fn read(&mut self, v: T, now: Instant) {
        if self.to != v {
            self.from = std::mem::replace(&mut self.to, v);
            self.at = Some(now);
        }
    }

    /// How far the move over `d` is (0...1), eased.
    fn done(&self, d: Duration, now: Instant) -> f32 {
        let since = |t| now.saturating_duration_since(t).as_secs_f32() / scaled(d).as_secs_f32();
        self.at.map_or(1.0, |t| match since(t) {
            t if t < 1.0 => ease(t),
            _ => 1.0,
        })
    }
}

/// Each value's and each number's last change, and when the last of their moves ends.
#[derive(Default)]
pub struct Eased {
    values: RefCell<HashMap<&'static str, Change<f32>>>,
    numbers: RefCell<HashMap<&'static str, Change<String>>>,
    ends: std::cell::Cell<Option<Instant>>,
}

impl Eased {
    /// Whether a value is on the move: it is to be drawn again soon.
    pub fn moving(&self, now: Instant) -> bool {
        self.ends.get().is_some_and(|t| now < t)
    }

    /// A move over `d` that `at` began, if any: `moving` until then.
    fn until(&self, at: Option<Instant>, d: Duration) {
        let end = at.map(|t| t + scaled(d));
        self.ends.set(self.ends.get().max(end));
    }

    /// `key` now reads `v`: where it is on its way there, over `d`.
    pub fn slide(&self, key: &'static str, v: f32, d: Duration, now: Instant) -> f32 {
        let mut m = self.values.borrow_mut();
        let c = m.entry(key).or_insert_with(|| Change::first(v));
        c.read(v, now);
        self.until(c.at, d);
        c.from + (c.to - c.from) * c.done(d, now)
    }

    /// The number `text` at font size `fs`, the digits that differ from its last reading rolling
    /// up into place and fading in (iter-864's `num`).
    pub fn roll(&self, key: &'static str, text: String, fs: f32) -> Div {
        let now = Instant::now();
        let mut m = self.numbers.borrow_mut();
        let c = m.entry(key).or_insert_with(|| Change::first(text.clone()));
        c.read(text, now);
        self.until(c.at, ROLL);
        // calm, no frame follows: a roll started now would leave the digit below its place
        let e = if crate::calm::quiet() {
            1.0
        } else {
            c.done(ROLL, now)
        };
        let mut row = div().flex().flex_none();
        for (j, ch) in c.to.chars().enumerate() {
            let digit = div().flex_none().child(ch.to_string());
            row = row.child(match e < 1.0 && c.from.chars().nth(j) != Some(ch) {
                true => (digit.relative().top(px(RISE * fs * (1.0 - e)))).opacity(e),
                false => digit,
            });
        }
        row
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_reading_slides_from_the_last_one_and_the_first_stands() {
        let (e, t) = (Eased::default(), Instant::now());
        let ms = |n| t + Duration::from_millis(n);
        let at = |v, n| e.slide("u", v, RING, ms(n));
        assert_eq!(at(0.4, 0), 0.4, "the first reading: no slide");
        assert!(!e.moving(ms(0)));
        assert_eq!(at(0.6, 1000), 0.4, "on its way from the last");
        let mid = at(0.6, 1100);
        assert!(0.4 < mid && mid < 0.6 && e.moving(ms(1100)), "{mid}");
        assert_eq!(at(0.6, 1450), 0.6, "there after 450 ms");
        assert!(!e.moving(ms(1450)), "and no more frames");
    }

    #[test]
    fn a_number_rolls_from_the_text_it_read_before() {
        let t = Instant::now();
        let mut c = Change::first("16:29".to_string());
        assert_eq!(c.done(ROLL, t), 1.0);
        c.read("16:30".into(), t);
        c.read("16:30".into(), t + ROLL / 2);
        assert_eq!((c.from.as_str(), c.at), ("16:29", Some(t)), "one roll");
        assert!(c.done(ROLL, t) < 0.01 && c.done(ROLL, t + ROLL) == 1.0);
    }
}
