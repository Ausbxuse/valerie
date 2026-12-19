//! Where the strip's columns go: the free strip (each at its share, scrolled to show the focused
//! one) or the window's views (a run of consecutive columns in its arrangement's slots).

use super::{Placed, Strip};
use crate::shell::keymap::Action;
use crate::views::model;

const FULL: [f32; 2] = [0.0, 1.0];
/// A lone terminal's narrowest width (iter-864's `min_col`).
const MIN_LONE: f32 = 240.0;

impl Strip {
    /// A views key changes the window's views; a width key goes back to the free strip, where
    /// widths show. True when the action was a views key.
    pub(super) fn views_key(&mut self, action: Action) -> bool {
        use Action::*;
        match action {
            Views(op) => {
                self.views.apply(op);
                true
            }
            Wider | Narrower | WidthPreset | DividerLeft | DividerRight | EqualSplit => {
                self.views.n = None;
                false
            }
            _ => false,
        }
    }

    /// Where each column goes in a viewport `vp` px wide with `gap` px between columns.
    pub fn place(&mut self, vp: f32, gap: f32) -> Vec<Placed> {
        let max = self.cols.get(self.focus).is_some_and(|c| c.max);
        match self.views.n {
            Some(_) if !self.cols.is_empty() && !max => self.slots(vp, gap),
            _ => self.free(vp, gap),
        }
    }

    /// A window's one column, a terminal (not the agent's, not maximised), sits centred at the
    /// shared column width `w` (iter-864's `placement`: the notes' and agent's measure), at least
    /// `MIN_LONE` and at most the viewport.
    pub fn centre_lone(&self, placed: &mut [Placed], vp: f32, w: f32) {
        let [p] = placed else { return };
        if p.id == super::AGENT || self.cols.first().is_some_and(|c| c.max) {
            return;
        }
        let w = w.max(MIN_LONE).min(vp).round();
        (p.x, p.w) = (((vp - w) / 2.0).round(), w);
    }

    /// The run of columns in the arrangement's slots; the others wait off either edge.
    fn slots(&mut self, vp: f32, gap: f32) -> Vec<Placed> {
        let n = self.cols.len();
        let k = self.views.effective(n, vp, gap);
        let first = model::first(n, k as usize, self.focus, self.views.first);
        self.views.first = first;
        let rects = if k == 1 {
            &[[0.0, 0.0, 1.0, 1.0]]
        } else {
            self.views.fractions(k)
        };
        let at = |id, x, w| Placed { id, x, w, y: FULL };
        (self.cols.iter().enumerate())
            .map(
                |(i, c)| match i.checked_sub(first).and_then(|j| rects.get(j)) {
                    Some(r) => {
                        let x0 = model::edge(r[0], vp, gap, true);
                        let x1 = model::edge(r[2], vp, gap, false);
                        let y = [r[1], r[3]];
                        Placed {
                            y,
                            ..at(c.id, x0, x1 - x0)
                        }
                    }
                    None if i < first => at(c.id, -vp - gap, vp),
                    None => at(c.id, vp + gap, vp),
                },
            )
            .collect()
    }

    /// Whether a column has only maximised ones beside it: no other fits next to it, so it fills
    /// the stage too (else half of it stood blank), and going between them resizes nothing.
    fn alone(&self, at: usize) -> bool {
        let full = |i: Option<usize>| i.and_then(|i| self.cols.get(i)).is_none_or(|c| c.max);
        self.cols.len() > 1 && full(at.checked_sub(1)) && full(Some(at + 1))
    }

    /// Each column at its share; scrolls just far enough to show the whole focused column (a
    /// column already in view stays put).
    fn free(&mut self, vp: f32, gap: f32) -> Vec<Placed> {
        let mut x = 0.0;
        let mut placed = Vec::with_capacity(self.cols.len());
        for (i, col) in self.cols.iter().enumerate() {
            let w = if col.max || self.alone(i) {
                vp
            } else {
                (col.share * (vp + gap) - gap).clamp(1.0, vp.max(1.0))
            };
            placed.push(Placed {
                id: col.id,
                x,
                w,
                y: FULL,
            });
            x += w + gap;
        }
        let total = x - gap;
        let Some(&focus) = placed.get(self.focus) else {
            return placed;
        };
        if focus.x < self.view {
            self.view = focus.x;
        } else if focus.x + focus.w > self.view + vp {
            self.view = focus.x + focus.w - vp;
        }
        self.view = self.view.clamp(0.0, (total - vp).max(0.0));
        for p in &mut placed {
            p.x -= self.view;
        }
        let on = |p: &&Placed| p.x >= -1.0 && p.x + p.w <= vp + 1.0;
        self.views.shown = placed.iter().filter(on).count() as u8;
        placed
    }
}

#[cfg(test)]
mod tests {
    use super::super::Strip;
    use crate::shell::keymap::Action::*;
    use crate::views::model::Op;

    const VP: f32 = 1200.0;
    const GAP: f32 = 10.0;

    fn strip(cols: usize) -> Strip {
        let mut s = Strip::default();
        for _ in 1..cols {
            s.open(1.0 / 3.0);
        }
        s
    }

    fn shown(s: &mut Strip) -> Vec<(u64, f32, f32, [f32; 2])> {
        let placed = s.place(VP, GAP);
        let on = placed.iter().filter(|p| p.x >= 0.0 && p.x < VP);
        on.map(|p| (p.id, p.x, p.w, p.y)).collect()
    }

    #[test]
    fn a_lone_terminal_sits_centred_at_the_column_width() {
        let mut s = Strip::bare();
        s.open(0.5);
        let mut placed = s.place(VP, GAP);
        s.centre_lone(&mut placed, VP, 614.0);
        assert_eq!((placed[0].x, placed[0].w), (293.0, 614.0));
        s.centre_lone(&mut placed, 500.0, 614.0);
        assert_eq!(
            (placed[0].x, placed[0].w),
            (0.0, 500.0),
            "never past the viewport"
        );
        s.apply(Maximise);
        let mut placed = s.place(VP, GAP);
        s.centre_lone(&mut placed, VP, 614.0);
        assert_eq!(
            (placed[0].x, placed[0].w),
            (0.0, VP),
            "maximised: the whole stage"
        );
        let agent = Strip::default();
        let mut placed = vec![agent.clone().place(VP, GAP)[0]];
        agent.centre_lone(&mut placed, VP, 614.0);
        assert_eq!(placed[0].w, VP, "the agent alone: the whole stage");
    }

    #[test]
    fn a_column_beside_a_maximised_one_fills_the_stage_and_focus_resizes_nothing() {
        let mut s = Strip::default();
        let term = s.open(0.5);
        s.apply(EqualSplit);
        s.apply(Maximise);
        assert_eq!(shown(&mut s), [(term, 0.0, VP, [0.0, 1.0])]);
        s.apply(FocusLeft);
        assert_eq!(shown(&mut s), [(0, 0.0, VP, [0.0, 1.0])]);
        s.apply(FocusRight);
        s.apply(Maximise);
        let half: Vec<f32> = shown(&mut s).iter().map(|p| p.2).collect();
        assert_eq!(half, [595.0, 595.0], "both back at their shares");
    }

    #[test]
    fn views_tile_a_run_and_a_width_key_frees_the_strip() {
        let mut s = strip(4);
        s.focus(0);
        s.place(VP, GAP);
        s.apply(Views(Op::Set(2)));
        assert_eq!(
            shown(&mut s),
            [(0, 0.0, 595.0, [0.0, 1.0]), (1, 605.0, 595.0, [0.0, 1.0])]
        );
        s.apply(Views(Op::Next));
        let stacked = shown(&mut s);
        assert_eq!(stacked[1].3, [0.5, 1.0], "stacked: the second below");
        assert_eq!(stacked[1].2, VP);
        // focus past the run's end scrolls it by one
        s.apply(FocusRight);
        s.apply(FocusRight);
        assert_eq!(
            shown(&mut s).iter().map(|p| p.0).collect::<Vec<_>>(),
            [1, 2]
        );
        s.apply(Views(Op::Step(1)));
        assert_eq!(shown(&mut s).len(), 3);
        // 1: the focused column alone, the stage wide
        s.apply(Views(Op::Set(1)));
        assert_eq!(shown(&mut s), [(2, 0.0, VP, [0.0, 1.0])]);
        s.apply(Wider);
        assert_eq!(s.views.n, None);
    }
}
