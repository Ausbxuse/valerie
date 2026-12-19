//! The rail's order of the windows changed: a window moved to another place (`Alt-Shift-q`…), or
//! all of them put in a new order (tmux's); the shown one stays shown.

use super::{Desk, Desks};

impl<T> Desk<T> {
    /// What names this window while the app runs, whatever its place.
    pub fn id(&self) -> u64 {
        self.id
    }
}

impl<T> Desks<T> {
    /// Moves the shown desk to place `to` in the rail (the last place when past the end).
    #[cfg(test)]
    pub fn move_to(&mut self, to: usize) -> bool {
        self.move_desk(self.at, to)
    }

    /// Moves desk `from` to place `to` (the last place when past the end): the desks between
    /// close up behind it.
    pub fn move_desk(&mut self, from: usize, to: usize) -> bool {
        let to = to.min(self.list.len() - 1);
        if to == from || from >= self.list.len() {
            return false;
        }
        let shown = self.list[self.at].id;
        let desk = self.list.remove(from);
        self.list.insert(to, desk);
        self.at = self.place_of(shown);
        true
    }

    /// Puts the desks in the order `order` gives (each place's desk, as an old place); false
    /// when it is the order they have, or not one of them each.
    pub fn reorder(&mut self, order: &[usize]) -> bool {
        let n = self.list.len();
        let each = order.len() == n && (0..n).all(|i| order.contains(&i));
        if !each || order.iter().enumerate().all(|(i, &o)| i == o) {
            return false;
        }
        let shown = self.list[self.at].id;
        let mut old: Vec<Option<Desk<T>>> = self.list.drain(..).map(Some).collect();
        self.list = order.iter().filter_map(|&o| old[o].take()).collect();
        self.at = self.place_of(shown);
        true
    }

    fn place_of(&self, id: u64) -> usize {
        self.list.iter().position(|d| d.id == id).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::Desks;
    use valerie_proto::AgentId;

    fn pids(desks: &Desks<u8>) -> Vec<u32> {
        let pid = |d: &super::Desk<u8>| d.agent.as_ref().map_or(0, |a| a.pid);
        desks.list().iter().map(pid).collect()
    }

    #[test]
    fn any_desk_moves_and_the_shown_one_stays_shown() {
        let id = |pid| AgentId {
            host: "hub1".into(),
            pid,
        };
        let mut desks = Desks::new(Some(id(1)));
        desks.adopt(&[id(2), id(3)], || 0);
        assert!(desks.move_desk(2, 0));
        assert_eq!((pids(&desks), desks.at()), (vec![3, 1, 2], 1));
        assert!(!desks.move_desk(1, 1));
        assert!(desks.reorder(&[2, 0, 1]));
        assert_eq!((pids(&desks), desks.at()), (vec![2, 3, 1], 2));
        assert!(!desks.reorder(&[0, 1, 2]), "the same order");
        assert!(!desks.reorder(&[0, 0, 1]), "not each desk once");
        assert!(desks.move_to(0));
        assert_eq!((pids(&desks), desks.at()), (vec![1, 2, 3], 0));
    }
}
