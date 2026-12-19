//! The strip's shared widths (iter-864 `column.divider_left/right`, `column.balance`): `Ctrl-Alt-h`
//! / `Ctrl-Alt-l` move the line beside the focused column a tenth, `Alt-m` gives every column an
//! equal share.

use super::Strip;

impl Strip {
    /// Moves the focused column's divider a tenth left (`by` < 0) or right: its right edge when
    /// a column is right of it, else its left edge. Both sides keep their narrowest share.
    pub(super) fn divider(&mut self, by: f32) {
        let f = self.focus;
        let (left, right) = if f + 1 < self.cols.len() {
            (f, f + 1)
        } else if f > 0 {
            (f - 1, f)
        } else {
            return;
        };
        let (min_l, min_r) = (self.min_at(left), self.min_at(right));
        let (a, b) = (self.cols[left].share, self.cols[right].share);
        let to = tenth(a + by).clamp(min_l, (a + b - min_r).max(min_l));
        if (to - a).abs() < 0.005 {
            return;
        }
        self.cols[left].share = to;
        self.cols[right].share = tenth(a + b - to);
        self.cols[left].max = false;
        self.cols[right].max = false;
    }

    /// Every column back to an equal share, none filling the window.
    pub(super) fn balance(&mut self) {
        let share = 1.0 / self.cols.len().max(1) as f32;
        for at in 0..self.cols.len() {
            let min = self.min_at(at);
            let col = &mut self.cols[at];
            col.max = false;
            col.share = share.max(min);
        }
    }

    fn min_at(&self, at: usize) -> f32 {
        if self.is_agent(at) {
            super::AGENT_MIN
        } else {
            super::MIN
        }
    }
}

/// Whole hundredths, so tenths added up stay tenths.
fn tenth(share: f32) -> f32 {
    (share * 100.0).round() / 100.0
}

#[cfg(test)]
mod tests {
    use super::super::Strip;
    use crate::shell::keymap::Action::*;

    fn shares(s: &Strip) -> Vec<f32> {
        s.widths().iter().map(|w| w.1).collect()
    }

    #[test]
    fn the_divider_moves_a_tenth_and_balance_evens() {
        let mut s = Strip::default();
        s.apply(WidthPreset); // agent 1 -> 2/3
        s.apply(WidthPreset); // -> 1/2
        s.open(0.5);
        s.apply(FocusLeft);
        s.apply(DividerLeft);
        assert_eq!(shares(&s), vec![0.4, 0.6], "the agent's right edge");
        s.apply(FocusRight);
        s.apply(DividerRight);
        assert_eq!(shares(&s), vec![0.5, 0.5], "the last column's left edge");
        for _ in 0..5 {
            s.apply(DividerLeft);
        }
        assert_eq!(shares(&s), vec![0.3, 0.7], "the agent keeps its narrowest");
        s.apply(EqualSplit);
        assert_eq!(shares(&s), vec![0.5, 0.5]);
        s.open(0.5);
        s.apply(Maximise);
        s.apply(EqualSplit);
        let w = s.widths();
        assert!(w.iter().all(|c| !c.2 && (c.1 - 1.0 / 3.0).abs() < 1e-6));
    }

    #[test]
    fn a_lone_column_has_no_divider() {
        let mut s = Strip::default();
        s.apply(DividerLeft);
        assert_eq!(shares(&s), vec![1.0]);
    }
}
