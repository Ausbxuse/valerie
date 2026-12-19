//! The rich note's scroll glides as it follows the caret (iter-864's md view `Scroller`, 150 ms): G, gg, Ctrl-d or a search far off move the note's offset on a spring, frame by frame; the wheel or a drag mid-glide (an offset it didn't set) ends it, and a held key lands it at once.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use gpui::{Pixels, ScrollHandle, point, px};

use super::smear::tick;
use crate::motion::{Spring, omega_for_settle};

/// iter-864's SCROLL_OMEGA: a scroll settles in 150 ms.
const OMEGA: f32 = omega_for_settle(0.150);

struct Run {
    spring: Spring,
    /// The offset the last frame set.
    set: f32,
    last: Option<Instant>,
}

/// The note's glide, shared by its frames.
#[derive(Clone, Default)]
pub struct Follow(Rc<RefCell<Option<Run>>>);

impl Follow {
    /// Glides the note's offset to `y` from where it is (there at once when `snap`).
    pub fn to(&self, scroll: &ScrollHandle, y: Pixels, snap: bool) {
        let was = scroll.offset();
        let mut run = self.0.borrow_mut();
        if snap {
            *run = None;
            return scroll.set_offset(point(was.x, y));
        }
        let at = f32::from(was.y);
        let r = run.get_or_insert_with(|| Run {
            spring: Spring::new(at, OMEGA).with_precision(0.25),
            set: at,
            last: None,
        });
        r.spring.retarget(f32::from(y));
    }

    /// The glide carried `by` with an offset the note set itself (rows above re-measured): it goes
    /// on to the same text, where an offset it didn't set (the wheel) would end it.
    pub fn shift(&self, by: f32) {
        if let Some(r) = self.0.borrow_mut().as_mut() {
            r.spring.shift(by);
            r.set += by;
        }
    }

    /// True while it glides.
    pub fn gliding(&self) -> bool {
        self.0.borrow().is_some()
    }

    /// This frame's step: the offset set; true while it still glides.
    pub fn frame(&self, scroll: &ScrollHandle) -> bool {
        let mut run = self.0.borrow_mut();
        let Some(r) = run.as_mut() else {
            return false;
        };
        let was = scroll.offset();
        if (f32::from(was.y) - r.set).abs() > 0.5 {
            *run = None;
            return false;
        }
        let moving = r.spring.step(tick(&mut r.last));
        r.set = r.spring.pos();
        scroll.set_offset(point(was.x, px(r.set)));
        if !moving {
            *run = None;
        }
        moving
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Frames until the glide rests (or 2 s); where the note ends up.
    fn land(f: &Follow, s: &ScrollHandle) -> f32 {
        let start = Instant::now();
        while f.frame(s) && start.elapsed().as_secs() < 2 {
            std::thread::sleep(std::time::Duration::from_millis(4));
        }
        f32::from(s.offset().y)
    }

    #[test]
    fn rows_measured_mid_glide_carry_it_and_the_wheel_ends_it() {
        // G: the note glides 4000 px down; the next frame finds the rows above 1.2 px taller
        // and moves its offset with them, as note_rows does
        let (f, s) = (Follow::default(), ScrollHandle::new());
        f.to(&s, px(-4000.0), false);
        assert!(f.frame(&s));
        let y = f32::from(s.offset().y);
        f.shift(-1.2);
        s.set_offset(point(px(0.0), px(y - 1.2)));
        assert!(f.gliding(), "the note's own offset ended the glide");
        assert!((land(&f, &s) + 4001.2).abs() < 0.5, "{:?}", s.offset());
        // the wheel mid-glide (an offset the note didn't set) still ends it where it is
        f.to(&s, px(0.0), false);
        f.frame(&s);
        s.set_offset(point(px(0.0), px(-3000.0)));
        assert!(!f.frame(&s) && !f.gliding());
        assert_eq!(f32::from(s.offset().y), -3000.0);
    }
}
