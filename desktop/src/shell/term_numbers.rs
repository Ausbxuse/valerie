//! The terminal numbers a column may not take on a host: the shown window's, every other window's on the same host (two windows never attach one shell, which one's close would end for both), and those another app is attached to.

use super::view::Shell;
use crate::term::{link, remote};

/// The machine a window's shells run on, as `Shell::window_host` resolves the shown one's: its
/// picked host, else its agent's; `None` for this machine.
pub fn desk_host(picked: Option<&str>, agent: Option<&str>, here: &str) -> Option<String> {
    let alias = remote::alias(picked.or(agent)?);
    (!alias.is_empty() && alias != here).then(|| alias.to_string())
}

/// The numbers of the windows whose shells run on `host`.
pub fn on_host<'a>(
    host: Option<&str>,
    windows: impl IntoIterator<Item = (Option<String>, &'a [usize])>,
) -> Vec<usize> {
    let same = |(h, _): &(Option<String>, &[usize])| h.as_deref() == host;
    let windows = windows.into_iter().filter(same);
    windows.flat_map(|(_, ns)| ns.iter().copied()).collect()
}

/// Use a fresh session name without an SSH round trip on the UI thread. tmux
/// reserves it atomically: `shell_line` only attaches if creation succeeded.
/// Saved sessions keep their existing numbers, including the old small ones.
pub(super) fn remote_number(saved: Option<usize>, open: &[usize]) -> (usize, bool) {
    use std::hash::{BuildHasher, RandomState};
    if let Some(n) = saved.filter(|n| !open.contains(n)) {
        return (n, false);
    }
    let mut n = RandomState::new().hash_one(std::process::id()) as usize;
    while n == 0 || open.contains(&n) {
        n = n.wrapping_add(1);
    }
    (n, true)
}

impl Shell {
    /// The terminal numbers in use on `host` (the shown window's): this window's, the other
    /// windows' there, and those another app is attached to.
    pub(super) fn used_terms(&self, host: Option<&str>) -> Vec<usize> {
        let here = link::this_machine();
        let shown = self.desks.at();
        let parked = self.desks.list().iter().enumerate();
        let parked = parked.filter(|(i, _)| *i != shown).map(|(_, d)| {
            let agent = d.agent.as_ref().map(|a| a.host.as_str());
            let ns: Vec<usize> = d.park.terms.iter().map(|(_, n)| *n).collect();
            (desk_host(d.host.as_deref(), agent, &here), ns)
        });
        let parked: Vec<(Option<String>, Vec<usize>)> = parked.collect();
        let lists = parked.iter().map(|(h, ns)| (h.clone(), ns.as_slice()));
        let mut used: Vec<usize> = self.terms.iter().map(|(_, n)| *n).collect();
        used.extend(on_host(host, lists));
        used.extend(link::busy_numbers(link::SERVER));
        used
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_unclaimed_saved_session_can_be_reattached() {
        for saved in [None, Some(2)] {
            let (n, fresh) = remote_number(saved, &[1, 2]);
            assert!(fresh && ![0, 1, 2].contains(&n));
            assert_eq!(remote_number(Some(n), &[1, 2]), (n, false));
        }
        assert_eq!(remote_number(Some(3), &[]), (3, false));
    }

    #[test]
    fn a_window_resolves_to_its_machine() {
        assert_eq!(
            desk_host(None, Some("hub1.tail"), "desk"),
            Some("hub1".into())
        );
        assert_eq!(
            desk_host(Some("gpu-001"), Some("hub1"), "desk"),
            Some("gpu-001".into())
        );
        assert_eq!(desk_host(None, Some("desk"), "desk"), None);
        assert_eq!(desk_host(None, None, "desk"), None);
    }

    #[test]
    fn only_the_same_hosts_numbers() {
        let hub1 = Some("hub1".to_string());
        let gpu = Some("gpu-001".to_string());
        let windows = [
            (hub1.clone(), &[21, 16][..]),
            (gpu, &[3][..]),
            (None, &[2][..]),
            (hub1, &[22][..]),
        ];
        assert_eq!(on_host(Some("hub1"), windows.clone()), vec![21, 16, 22]);
        assert_eq!(on_host(None, windows.clone()), vec![2]);
        assert_eq!(on_host(Some("gpu-001"), windows), vec![3]);
    }
}
