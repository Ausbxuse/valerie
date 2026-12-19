//! Host sessions (iter-864's host-sessions): the windows grouped by the machine they are on; the rail lists the shown window's session, Alt-1..5 and a host tab's click switch to a
//! session, landing on the window last shown there (else its first).

use gpui::{Context, Window};

use super::deskops::Parked;
use super::desks::Desk;
use super::host_tabs::{Sources, Tab};
use super::view::Shell;
use crate::term::hostname::short;
use valerie_proto::Status;

/// The session a window is in: the machine picked for its shells (`Alt-Shift-Enter`), else its
/// agent's, else this one. iter-864's windows were each machine's own tmux windows: hub1's agents
/// were on hub1's rail, never on desk's.
pub fn session_of(desk: &Desk<Parked>) -> String {
    let here = crate::term::link::this_machine();
    let agent = desk.agent.as_ref().map(|a| a.host.as_str());
    machine(desk.host.as_deref(), agent, &here)
}

fn machine(picked: Option<&str>, agent: Option<&str>, here: &str) -> String {
    let picked = picked.map(crate::term::remote::alias);
    let named = [picked, agent]
        .into_iter()
        .flatten()
        .find(|h| !h.is_empty());
    short(named.filter(|h| *h != "local").unwrap_or(here))
}

/// The places of the windows in `session`, in rail order (`sessions`: each window's).
pub fn windows_in(sessions: &[String], session: &str) -> Vec<usize> {
    (0..sessions.len())
        .filter(|&i| sessions[i] == session)
        .collect()
}

/// The window `by` places from window `at` among its session's, as iter-864: the stack has ends,
/// so past the first or the last there is none.
fn beside(sessions: &[String], at: usize, by: isize) -> Option<usize> {
    let mine = windows_in(sessions, &sessions[at]);
    let here = mine.iter().position(|&i| i == at)?;
    mine.get(here.checked_add_signed(by)?).copied()
}

impl Shell {
    /// Every window's session, in rail order.
    pub(super) fn sessions(&self) -> Vec<String> {
        self.desks.list().iter().map(session_of).collect()
    }

    /// Every window's session and whether its agent works, in rail order.
    fn session_work(&self, cx: &gpui::App) -> Vec<(String, bool)> {
        let list = &self.agents.read(cx).state().list;
        let works = |d: &Desk<Parked>| {
            let id = d.agent.as_ref();
            list.iter()
                .any(|a| Some(&a.id()) == id && a.status == Status::Busy)
        };
        (self.desks.list().iter())
            .map(|d| (session_of(d), works(d)))
            .collect()
    }

    /// The places of the windows the rail lists: the shown window's session's.
    pub(super) fn rail_windows(&self) -> Vec<usize> {
        let all = self.sessions();
        windows_in(&all, &all[self.desks.at()])
    }

    /// Alt-1..5 / a host tab (`tab`, 0-based, in the tabs' order): that machine's window shown
    /// last, else its first; a machine without a window, or the shown one, does nothing.
    pub(super) fn go_session(&mut self, tab: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(name) = self
            .host_tabs(None, cx)
            .into_iter()
            .nth(tab)
            .map(|t| t.name)
        else {
            return;
        };
        let all = self.sessions();
        if all[self.desks.at()] == name {
            return;
        }
        let last = self.desks.latest(|d| session_of(d) == name);
        if let Some(to) = last.or_else(|| windows_in(&all, &name).first().copied()) {
            self.go_desk(to, window, cx);
        }
    }

    /// The host tabs (`current`: the shown window's machine).
    pub(super) fn host_tabs(&self, current: Option<&str>, cx: &gpui::App) -> Vec<Tab> {
        let agents = self.agents.read(cx).state();
        let src = Sources {
            here: &short(&crate::term::link::this_machine()),
            hosts: &agents.hosts,
            agents: &agents.list,
            sessions: &self.session_work(cx),
        };
        super::host_tabs::tabs(&src, current, self.link)
    }

    /// Alt-j / Alt-k: the window below or above on the rail; never another machine's.
    pub(super) fn step_window(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = beside(&self.sessions(), self.desks.at(), by) {
            self.go_desk(to, window, cx);
        }
    }

    /// Alt-q..t (`k`, 0-based): with windows on two or more machines, the k-th window of the
    /// shown session (none there: nothing); else the k-th window.
    pub(super) fn key_window(&self, k: usize) -> Option<usize> {
        let all = self.sessions();
        if all.iter().all(|s| *s == all[0]) {
            return Some(k);
        }
        windows_in(&all, &all[self.desks.at()]).get(k).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::{beside, machine, windows_in};

    #[test]
    fn a_window_is_on_the_picked_machine_else_its_agents_else_this_one() {
        assert_eq!(machine(None, Some("hub1"), "desk"), "hub1");
        assert_eq!(machine(None, None, "desk"), "desk");
        assert_eq!(machine(Some("gpu-001"), Some("hub1"), "desk"), "gpu-001");
        assert_eq!(machine(Some("local"), None, "desk"), "desk");
        assert_eq!(machine(None, Some(""), "desk"), "desk");
    }

    #[test]
    fn a_session_is_its_machines_windows() {
        let all: Vec<String> = ["desk", "hub1", "desk", "gpu-001", "hub1"]
            .map(String::from)
            .into();
        assert_eq!(windows_in(&all, "desk"), [0, 2]);
        assert_eq!(windows_in(&all, "hub1"), [1, 4]);
        assert_eq!(windows_in(&all, "gpu-001"), [3]);
        assert!(windows_in(&all, "other").is_empty());
    }

    #[test]
    fn a_step_stays_on_its_machine_and_stops_at_the_ends() {
        let all: Vec<String> = ["desk", "hub1", "desk", "hub1", "desk"]
            .map(String::from)
            .into();
        for (at, by, to) in [
            (0, 1, Some(2)),
            (2, 1, Some(4)),
            (4, 1, None),
            (4, -1, Some(2)),
            (0, -1, None),
            (1, 1, Some(3)),
            (3, 1, None),
        ] {
            assert_eq!(beside(&all, at, by), to, "{at} {by}");
        }
    }
}
