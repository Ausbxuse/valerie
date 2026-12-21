//! Columns brought beside the focused one (iter-864 `make_room_beside_agent`, the drawer's
//! `SummonShell`): the agent makes room for the incoming column.

use super::{AGENT_BESIDE, ColId, Strip};

/// A bare window's lone column's share once a second column opens beside it.
const LONE_BESIDE: f32 = 0.5;

impl Strip {
    /// Fit the neighbour beside a full-width agent while respecting its minimum.
    /// Existing user-selected widths stay in place.
    pub(super) fn make_room(&mut self, share: f32) {
        if let [lone] = &mut self.cols[..]
            && !self.agent
            && (lone.max || lone.share > 0.999)
        {
            (lone.max, lone.share, self.view) = (false, LONE_BESIDE, 0.0);
            return;
        }
        if !self.is_agent(self.focus) {
            return;
        }
        let agent = &mut self.cols[0];
        if agent.max || agent.share > 0.999 {
            agent.max = false;
            agent.share = (1.0 - share).clamp(super::AGENT_MIN, AGENT_BESIDE);
            self.view = 0.0;
        }
    }

    /// Moves column `id` right of the focused one and focuses it; the column left is where the
    /// drawer goes back to (none: the agent's).
    pub fn bring_beside(&mut self, id: ColId) {
        let from = self.focused();
        if id == from || self.is_agent_id(id) {
            return self.focus(id);
        }
        let Some(at) = self.cols.iter().position(|c| c.id == id) else {
            return;
        };
        self.make_room(self.cols[at].share);
        let col = self.cols.remove(at);
        let f = self.cols.iter().position(|c| c.id == from).unwrap_or(0);
        self.cols.insert(f + 1, col);
        self.focus = f;
        self.set_focus(f + 1);
        if self.is_agent_id(from) {
            self.back = None;
        }
    }

    fn is_agent_id(&self, id: ColId) -> bool {
        self.agent && self.cols.first().is_some_and(|c| c.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AGENT, Strip};

    fn order(s: &Strip) -> Vec<u64> {
        s.ids().collect()
    }

    #[test]
    fn a_column_comes_beside_the_focus_and_the_focus_is_kept_to_go_back() {
        let mut s = Strip::default();
        let (a, b, c) = (s.open(0.3), s.open(0.3), s.open(0.3));
        s.focus(a);
        s.bring_beside(c);
        assert_eq!(order(&s), [AGENT, a, c, b]);
        assert_eq!((s.focused(), s.back()), (c, Some(a)));
        s.focus(AGENT);
        s.bring_beside(b);
        assert_eq!(order(&s), [AGENT, b, a, c]);
        assert_eq!((s.focused(), s.back()), (b, None));
        s.bring_beside(b);
        assert_eq!(order(&s), [AGENT, b, a, c]);
    }

    #[test]
    fn from_the_whole_window_agent_it_makes_room() {
        let mut s = Strip::default();
        let a = s.open(0.5);
        s.focus(AGENT);
        s.apply(super::super::Action::Maximise);
        s.bring_beside(a);
        let agent = s.widths()[0];
        assert_eq!((agent.1, agent.2), (0.5, false));
    }
}
