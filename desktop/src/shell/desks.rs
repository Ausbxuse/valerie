//! The windows (iter-864's desks): each a strip of columns around one agent, in rail order; which
//! one is shown and which was shown before. The shown desk's columns live in the shell; the
//! others' are parked here (`T`), swapped in on a switch.

use valerie_proto::AgentId;

/// One window: its agent and, while it isn't shown, its parked columns.
#[derive(Debug)]
pub struct Desk<T> {
    id: u64,
    pub agent: Option<AgentId>,
    /// A window made without an agent (`Alt-Enter`, `Alt-Shift-n`) and the directory it was made
    /// in; no agent ever takes it.
    pub dir: Option<String>,
    /// The machine its shells run on, when picked (`Alt-Shift-Enter`); else its agent's.
    pub host: Option<String>,
    /// The name it was given (iter-864 `prefix ,`), over its agent's or folder's.
    pub name: Option<String>,
    /// The folder it was moved to ("Window: change directory"), over its agent's or `dir`: new
    /// terminals start there; running ones stay.
    pub root: Option<String>,
    /// A long command finished in one of its terminals while it was hidden (iter-864 row 38);
    /// cleared when it is shown.
    pub alert: bool,
    pub park: T,
}

#[derive(Debug)]
pub struct Desks<T> {
    list: Vec<Desk<T>>,
    at: usize,
    /// The desks shown before the current one, the latest last: `Alt-;` and a close go back.
    recent: Vec<u64>,
    /// Where the `Alt-o` chain began: the desk shown before its first step (`Alt-Shift-o`).
    origin: Option<u64>,
    next: u64,
}

impl<T: Default> Desks<T> {
    /// One desk, shown, following `agent`.
    pub fn new(agent: Option<AgentId>) -> Self {
        let first = Desk {
            id: 0,
            agent,
            dir: None,
            host: None,
            name: None,
            root: None,
            alert: false,
            park: T::default(),
        };
        Desks {
            list: vec![first],
            at: 0,
            recent: Vec::new(),
            origin: None,
            next: 1,
        }
    }

    pub fn list(&self) -> &[Desk<T>] {
        &self.list
    }

    /// The shown desk's place in the rail.
    pub fn at(&self) -> usize {
        self.at
    }

    /// The desk shown before the current one (`Alt-;`), while it is open.
    pub fn before(&self) -> Option<usize> {
        self.latest(|_| true)
    }

    /// The desk shown most recently, before the current one, among those `pick` takes.
    pub fn latest(&self, pick: impl Fn(&Desk<T>) -> bool) -> Option<usize> {
        let place = |id: &u64| self.list.iter().position(|d| d.id == *id);
        let mut ids = self.recent.iter().rev().filter_map(place);
        ids.find(|at| pick(&self.list[*at]))
    }

    /// The shown desk now follows this agent (a window without an agent never does); never one
    /// another desk has: an agent has one window.
    pub fn set_agent(&mut self, agent: AgentId) {
        if self.find(&agent).is_some() {
            return;
        }
        let desk = &mut self.list[self.at];
        if desk.dir.is_none() {
            desk.agent = Some(agent);
        }
    }

    /// The shown desk's picked host, and picking one.
    pub fn host(&self) -> Option<&str> {
        self.list[self.at].host.as_deref()
    }

    pub fn set_host(&mut self, host: Option<String>) {
        self.list[self.at].host = host;
    }

    /// The shown desk, to rename it or move its folder.
    pub fn shown_mut(&mut self) -> &mut Desk<T> {
        &mut self.list[self.at]
    }

    /// The shown desk's directory when it has no agent.
    pub fn dir(&self) -> Option<&str> {
        self.list[self.at].dir.as_deref()
    }

    /// Every listed agent without a desk gets one: the shown desk takes the first when it has no
    /// agent (as at start), the rest are added at the end of the rail with `fresh` columns.
    /// Returns the agent the shown desk took.
    pub fn adopt(&mut self, agents: &[AgentId], mut fresh: impl FnMut() -> T) -> Option<AgentId> {
        let mut took = None;
        for agent in agents {
            if self.find(agent).is_some() {
                continue;
            }
            let shown = &self.list[self.at];
            if shown.agent.is_none() && shown.dir.is_none() {
                self.list[self.at].agent = Some(agent.clone());
                took = Some(agent.clone());
                continue;
            }
            let desk = Desk {
                id: self.next,
                agent: Some(agent.clone()),
                dir: None,
                host: None,
                name: None,
                root: None,
                alert: false,
                park: fresh(),
            };
            self.next += 1;
            self.list.push(desk);
        }
        took
    }

    /// Desks whose agent is gone take back the live agent that is the same one under a new pid
    /// (a restart, a resume, a reboot): same host and the same `who` (folder and name) as the
    /// gone one was last seen with. Each agent and each desk at most once, in rail order.
    /// Returns the (gone, new) pairs.
    pub fn reclaim<K: PartialEq>(
        &mut self,
        live: &[(AgentId, K)],
        was: impl Fn(&AgentId) -> Option<K>,
    ) -> Vec<(AgentId, AgentId)> {
        let mut moved = Vec::new();
        for at in 0..self.list.len() {
            let Some(old) = self.list[at].agent.clone() else {
                continue;
            };
            let Some(who) = was(&old).filter(|_| live.iter().all(|(id, _)| *id != old)) else {
                continue;
            };
            let same = |(id, k): &&(AgentId, K)| id.host == old.host && *k == who;
            let free = live
                .iter()
                .filter(same)
                .find(|(id, _)| self.find(id).is_none());
            if let Some((new, _)) = free {
                moved.push((old, new.clone()));
                self.list[at].agent = Some(new.clone());
            }
        }
        moved
    }

    /// The desk whose agent this is.
    pub fn find(&self, agent: &AgentId) -> Option<usize> {
        self.list
            .iter()
            .position(|d| d.agent.as_ref() == Some(agent))
    }

    /// Shows desk `to`: the shown one's columns (`live`) are parked, `to`'s come out into `live`.
    /// False when it's the shown one or there's no such desk.
    /// Any switch but an `Alt-o` step ends the chain.
    pub fn go(&mut self, to: usize, live: &mut T) -> bool {
        self.origin = None;
        self.swap_to(to, live)
    }

    /// An `Alt-o` step to desk `to`: the chain's first step remembers the desk it left.
    pub fn visit(&mut self, to: usize, live: &mut T) -> bool {
        let from = self.list[self.at].id;
        let moved = self.swap_to(to, live);
        if moved && self.origin.is_none() {
            self.origin = Some(from);
        }
        moved
    }

    /// `Alt-Shift-o`: back to the desk the `Alt-o` chain began on, ending it; false with no chain
    /// (or its desk closed).
    pub fn back_to_origin(&mut self, live: &mut T) -> bool {
        let id = self.origin.take();
        let at = id.and_then(|id| self.list.iter().position(|d| d.id == id));
        at.is_some_and(|to| self.swap_to(to, live))
    }

    fn swap_to(&mut self, to: usize, live: &mut T) -> bool {
        if to == self.at || to >= self.list.len() {
            return false;
        }
        std::mem::swap(live, &mut self.list[self.at].park);
        std::mem::swap(live, &mut self.list[to].park);
        let (from, now) = (self.list[self.at].id, self.list[to].id);
        self.recent.retain(|id| *id != from && *id != now);
        self.recent.push(from);
        self.at = to;
        self.list[to].alert = false;
        true
    }

    /// Marks desk `i` (a long command finished there) unless it is the one shown.
    pub fn alert(&mut self, i: usize) {
        if i != self.at
            && let Some(d) = self.list.get_mut(i)
        {
            d.alert = true;
        }
    }

    /// A new desk for `agent` after the last, with `fresh` columns; shown.
    #[cfg(test)]
    pub fn add(&mut self, agent: AgentId, fresh: T, live: &mut T) {
        self.insert(Some(agent), None, fresh, live);
    }

    /// A new desk without an agent, made in `dir`, after the last; shown.
    pub fn add_bare(&mut self, dir: String, fresh: T, live: &mut T) {
        self.insert(None, Some(dir), fresh, live);
    }

    /// A new desk after the last (iter-864's window n+1), shown (a restored window: agent and
    /// folder as saved).
    pub fn insert(&mut self, agent: Option<AgentId>, dir: Option<String>, fresh: T, live: &mut T) {
        let desk = Desk {
            id: self.next,
            agent,
            dir,
            host: None,
            name: None,
            root: None,
            alert: false,
            park: fresh,
        };
        self.next += 1;
        self.list.push(desk);
        self.go(self.list.len() - 1, live);
    }

    /// Closes the shown desk and shows, as iter-864's `close_target`: the desk shown just before
    /// it when on the same host (`same_host`), else the nearest on that host (left, then right),
    /// else the one before, else its left neighbour; the closed desk's columns out. The last
    /// desk stays: `None`.
    pub fn close(&mut self, live: &mut T, same_host: impl Fn(&Desk<T>) -> bool) -> Option<T> {
        if self.list.len() < 2 {
            return None;
        }
        let (i, n) = (self.at, self.list.len());
        let here = |j: &usize| *j != i && same_host(&self.list[*j]);
        let last = self
            .recent
            .last()
            .and_then(|id| self.list.iter().position(|d| d.id == *id));
        let to = (last.filter(here))
            .or_else(|| (0..i).rev().find(here))
            .or_else(|| (i + 1..n).find(here))
            .or(last)
            .unwrap_or(if i == 0 { 1 } else { i - 1 });
        let to = if to > i { to - 1 } else { to };
        let closed = std::mem::take(live);
        let gone = self.list.remove(i).id;
        self.recent.retain(|id| *id != gone);
        std::mem::swap(live, &mut self.list[to].park);
        let now = self.list[to].id;
        self.recent.retain(|id| *id != now);
        self.at = to;
        Some(closed)
    }
}

#[path = "desks_order.rs"]
mod order;

#[path = "desks_ended.rs"]
mod ended;

#[cfg(test)]
#[path = "desks_tests.rs"]
mod tests;
