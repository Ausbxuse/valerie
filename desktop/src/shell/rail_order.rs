//! The rail follows tmux: on each machine its agents' windows stand in the order the server lists
//! them (their tmux windows' order), and stay in step when tmux's order changes; a window without
//! a listed agent (a bare window, a gone agent's) keeps its place after the window before it.

use gpui::Context;

use super::view::Shell;

/// The rail's new order, as old places: within each machine (`machines[i]`, each window's) the
/// windows with a listed agent (`rank[i]`: its place in the server's list) take the list's order,
/// each other window coming along after the one before it (those before any agent's stay first).
/// Each machine's windows keep the places the machine had among the others'.
pub fn follow(machines: &[String], rank: &[Option<usize>]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..machines.len()).collect();
    let mut done: Vec<&String> = Vec::new();
    for m in machines {
        if done.contains(&m) {
            continue;
        }
        done.push(m);
        let places: Vec<usize> = (0..machines.len()).filter(|&i| machines[i] == *m).collect();
        // runs: an agent's window and the windows after it until the next agent's
        let mut runs: Vec<(Option<usize>, Vec<usize>)> = Vec::new();
        for &i in &places {
            match (rank[i], runs.last_mut()) {
                (None, Some(run)) => run.1.push(i),
                (r, _) => runs.push((r, vec![i])),
            }
        }
        runs.sort_by_key(|(r, _)| *r);
        let sorted = runs.into_iter().flat_map(|(_, run)| run);
        for (place, i) in places.into_iter().zip(sorted) {
            order[place] = i;
        }
    }
    order
}

impl Shell {
    /// Puts the rail in tmux's order (the server's list); not while a tile is held, nor while a
    /// move sent is not in the list yet.
    pub(super) fn follow_tmux(&mut self, cx: &mut Context<Self>) {
        let list = &self.agents.read(cx).state().list;
        let listed: Vec<_> = list.iter().map(|a| a.id()).collect();
        if self.rail_hold.as_ref().is_some_and(|h| h.holds(&listed)) || self.rail_drag.is_some() {
            return;
        }
        self.rail_hold = None;
        let rank: Vec<Option<usize>> = (self.desks.list().iter())
            .map(|d| {
                let id = d.agent.as_ref()?;
                list.iter().position(|a| a.id() == *id)
            })
            .collect();
        let order = follow(&self.sessions(), &rank);
        if self.desks.reorder(&order) {
            self.session_changed(cx);
            cx.notify();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::follow;

    fn machines(m: &str) -> Vec<String> {
        m.chars().map(|c| c.to_string()).collect()
    }

    #[test]
    fn agents_windows_take_tmuxs_order() {
        let order = follow(&machines("ttt"), &[Some(2), Some(0), Some(1)]);
        assert_eq!(order, [1, 2, 0]);
        let same = follow(&machines("ttt"), &[Some(0), Some(1), Some(2)]);
        assert_eq!(same, [0, 1, 2]);
    }

    #[test]
    fn a_bare_window_stays_after_the_window_before_it() {
        // b, A, c, B  with tmux listing B before A: b stays first, c goes along with A
        let order = follow(&machines("tttt"), &[None, Some(1), None, Some(0)]);
        assert_eq!(order, [0, 3, 1, 2]);
    }

    #[test]
    fn each_machine_keeps_its_places() {
        // t1 r1 t0 r0: hub1's two swap in hub1's places, desk's in desk's
        let order = follow(&machines("trtr"), &[Some(1), Some(3), Some(0), Some(2)]);
        assert_eq!(order, [2, 3, 0, 1]);
    }

    #[test]
    fn a_gone_agents_window_is_like_a_bare_one() {
        let order = follow(&machines("ttt"), &[Some(1), None, Some(0)]);
        assert_eq!(order, [2, 0, 1]);
    }
}
