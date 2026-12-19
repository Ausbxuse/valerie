//! The open tray's file chips as state: which edited file's diff shows (by path, so it stays on
//! its file as edits come in), h / l moving the pick, and the diff sliding in from the side
//! moved toward on a spring (the mockup's 240 ms slide, 18 px).

use std::time::Instant;

use gpui::ScrollHandle;

use super::super::copy::Copied;
use super::super::tray::Edit;
use crate::motion::{Spring, omega_for_settle};

/// The slide settles in the mockup's 240 ms.
const OMEGA: f32 = omega_for_settle(0.24);

#[derive(Default)]
pub struct Chips {
    /// The tray is open.
    pub open: bool,
    /// The picked file's path; None: no chip picked yet (the card shows nothing).
    pub sel: Option<String>,
    /// 1 → 0 as the diff slides in; `dir` the side it comes from (+1 the right, −1 the left).
    slide: Option<(Spring, f32)>,
    frame_at: Option<Instant>,
    /// The chip row's sideways scroll (a picked chip is scrolled to).
    pub scroll: ScrollHandle,
    /// The diff card's Copy button.
    pub copied: Copied,
}

impl Chips {
    /// The picked file's place among `edits`, if it is still there.
    pub fn at(&self, edits: &[Edit]) -> Option<usize> {
        let sel = self.sel.as_deref()?;
        edits.iter().position(|e| e.path == sel)
    }

    /// Picks chip `i`: its diff slides in from the side it lies on from the last pick (fades in
    /// when none was picked; stays when it is the same chip).
    pub fn pick(&mut self, i: usize, edits: &[Edit]) {
        let Some(e) = edits.get(i) else { return };
        let dir = match self.at(edits) {
            Some(was) if was == i => return,
            Some(was) if was < i => 1.0,
            Some(_) => -1.0,
            None => 0.0,
        };
        self.sel = Some(e.path.clone());
        let mut s = Spring::new(1.0, OMEGA).with_precision(0.002);
        s.retarget(0.0);
        self.slide = Some((s, dir));
        self.frame_at = None;
        self.scroll.scroll_to_item(i);
    }

    /// h / ← (`by` −1) or l / → (+1): the previous or next chip, kept at the ends.
    pub fn step(&mut self, by: i32, edits: &[Edit]) {
        if let Some(i) = moved(self.at(edits), edits.len(), by) {
            self.pick(i, edits);
        }
    }

    /// The slide a frame on at `now`: (how far still to go 0…1, its side); None at rest.
    pub fn frame(&mut self, now: Instant) -> Option<(f32, f32)> {
        let (s, dir) = self.slide.as_mut()?;
        let dt = self
            .frame_at
            .map_or(1.0 / 60.0, |t| (now - t).as_secs_f32());
        let moving = s.step(dt);
        let at = (s.pos(), *dir);
        self.frame_at = Some(now);
        if !moving {
            (self.slide, self.frame_at) = (None, None);
        }
        Some(at)
    }
}

/// The chip `by` from `at` among `n`, kept within them; none picked, either way picks the first.
pub fn moved(at: Option<usize>, n: usize, by: i32) -> Option<usize> {
    if n == 0 {
        return None;
    }
    let Some(at) = at else { return Some(0) };
    Some(at.saturating_add_signed(by as isize).min(n - 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edits(paths: &[&str]) -> Vec<Edit> {
        let edit = |p: &&str| Edit {
            path: (*p).into(),
            ..Edit::default()
        };
        paths.iter().map(edit).collect()
    }

    #[test]
    fn h_and_l_move_within_the_files_and_stop_at_the_ends() {
        assert_eq!(moved(None, 4, 1), Some(0));
        assert_eq!(moved(None, 4, -1), Some(0));
        assert_eq!(moved(Some(0), 4, 1), Some(1));
        assert_eq!(moved(Some(3), 4, 1), Some(3));
        assert_eq!(moved(Some(0), 4, -1), Some(0));
        assert_eq!(moved(Some(2), 4, -1), Some(1));
        assert_eq!(moved(None, 0, 1), None);
    }

    #[test]
    fn the_pick_follows_its_file_and_slides_from_the_side_moved_to() {
        let files = edits(&["a.rs", "b.rs", "c.rs"]);
        let mut c = Chips::default();
        assert_eq!(c.at(&files), None, "nothing shows until a chip is picked");
        c.step(1, &files);
        assert_eq!(c.sel.as_deref(), Some("a.rs"));
        assert_eq!(
            c.frame(Instant::now()).map(|f| f.1),
            Some(0.0),
            "first: fades in"
        );
        c.pick(2, &files);
        assert_eq!(
            c.frame(Instant::now()).map(|f| f.1),
            Some(1.0),
            "right: from the right"
        );
        c.step(-1, &files);
        assert_eq!(c.sel.as_deref(), Some("b.rs"));
        assert_eq!(c.frame(Instant::now()).map(|f| f.1), Some(-1.0));
        // a new file ahead of it: the pick stays on b.rs, now third
        let grown = edits(&["new.rs", "a.rs", "b.rs", "c.rs"]);
        assert_eq!(c.at(&grown), Some(2));
        // its file gone: nothing picked
        assert_eq!(c.at(&edits(&["a.rs"])), None);
    }

    #[test]
    fn the_slide_comes_to_rest() {
        let files = edits(&["a.rs", "b.rs"]);
        let mut c = Chips::default();
        c.pick(1, &files);
        let t0 = Instant::now();
        let first = c.frame(t0).unwrap().0;
        let reduced = crate::motion::reduced();
        assert!(reduced || (first > 0.5 && first < 1.0), "{first}");
        let late = t0 + std::time::Duration::from_secs(2);
        assert!(c.frame(late).is_some_and(|f| f.0 == 0.0));
        assert_eq!(c.frame(late), None, "at rest: no more frames");
    }
}
