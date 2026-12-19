//! A step's body opening and shutting on a spring, as iter-864's (settles in 160 ms): its
//! height grows from 0 to the body's own (clipped meanwhile) and back. Frames only while one moves.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};

use crate::motion::{Spring, omega_for_settle};

/// iter-864's `REVEAL_OMEGA`.
const OMEGA: f32 = omega_for_settle(0.16);

#[derive(Default)]
pub struct Reveal {
    springs: HashMap<String, Spring>,
    /// Each body's height as last laid out (logical px).
    heights: Rc<RefCell<HashMap<String, f32>>>,
    frame_at: Option<Instant>,
}

impl Reveal {
    /// `key`'s body starts opening (`open`) or shutting.
    pub fn toggle(&mut self, key: &str, open: bool) {
        let from = if open { 0.0 } else { 1.0 };
        let s = self
            .springs
            .entry(key.to_owned())
            .or_insert_with(|| Spring::new(from, OMEGA).with_precision(0.002));
        s.retarget(if open { 1.0 } else { 0.0 });
        self.frame_at = None;
    }

    /// Moves every body a frame on; the keys still moving (empty: no more frames).
    pub fn step(&mut self, now: Instant) -> Vec<String> {
        // the first frame after rest steps one 60 Hz frame (iter-864's `Animator`)
        let dt = self
            .frame_at
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f32());
        self.springs.retain(|_, s| s.step(dt));
        self.frame_at = (!self.springs.is_empty()).then_some(now);
        self.springs.keys().cloned().collect()
    }

    /// Whether `key`'s body is drawn: open, or still shutting.
    pub fn shown(&self, key: &str, open: bool) -> bool {
        open || self.springs.contains_key(key)
    }

    /// `body` as drawn this frame: its own height at rest, a share of it while it moves.
    pub fn wrap(&self, key: &str, body: impl IntoElement) -> AnyElement {
        let (k, heights) = (key.to_owned(), self.heights.clone());
        let inner = div().flex_none().child(body);
        let el = div()
            .overflow_hidden()
            .child(inner)
            .on_children_prepainted(move |b, _, _| {
                if let Some(b) = b.first() {
                    heights
                        .borrow_mut()
                        .insert(k.clone(), f32::from(b.size.height));
                }
            });
        match self.springs.get(key) {
            Some(s) => {
                let h = self.heights.borrow().get(key).copied().unwrap_or(0.0);
                el.h(px(height(h, s.pos()))).into_any_element()
            }
            None => el.into_any_element(),
        }
    }
}

impl super::rows::Ctx<'_> {
    /// `key`'s body under its line when open or still shutting (`body` builds it), sliding.
    pub fn revealed<E: IntoElement>(
        &self,
        key: &str,
        open: bool,
        body: impl FnOnce() -> E,
    ) -> Option<AnyElement> {
        match self.reveal {
            Some(r) if r.shown(key, open) => Some(r.wrap(key, body())),
            Some(_) => None,
            None => open.then(|| body().into_any_element()),
        }
    }
}

/// The clipped height of a body `full` high, `v` of the way open.
fn height(full: f32, v: f32) -> f32 {
    (full * v).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_body_opens_over_160_ms_then_stops_asking_for_frames() {
        let mut r = Reveal::default();
        r.toggle("s1", true);
        let t0 = Instant::now();
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        assert_eq!(r.step(at(0)), ["s1"]);
        assert!(r.springs["s1"].pos() > 0.0, "the first frame already moves");
        let mut ms = 0;
        let mut seen = Vec::new();
        while !r.step(at(ms)).is_empty() {
            seen.push((ms, height(200.0, r.springs["s1"].pos())));
            ms += 8;
        }
        let near = |m: u64| seen.iter().find(|(t, _)| *t >= m).unwrap().1;
        assert!(
            near(40) > 60.0 && near(40) < 140.0,
            "mid-way at 40 ms: {}",
            near(40)
        );
        assert!(near(160) > 196.0, "99 % open at 160 ms: {}", near(160));
        assert!(ms < 300, "at rest after {ms} ms");
        assert!(
            r.shown("s1", true) && !r.shown("s1", false),
            "rest: drawn as open/shut"
        );
        r.toggle("s1", false);
        assert!(r.shown("s1", false), "drawn while it shuts");
    }
}
