//! A finish shows only once it has lasted `HOLD`: an agent shown working whose new status is
//! idle stays working until then (a subagent's report-back ends the turn for about a second).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use valerie_proto::{Agent, AgentId, Status};

/// How long a finish has to last before it shows.
pub const HOLD: Duration = Duration::from_millis(2500);

/// When each held agent's finish began, and the list as the server last sent it.
#[derive(Default)]
pub struct Steady {
    since: HashMap<AgentId, Instant>,
    pub raw: Vec<Agent>,
}

impl Steady {
    /// The list to show for the server's `list`, given the one `shown`; and when the next hold
    /// ends (the caller shows `raw` again then).
    pub fn hold(
        &mut self,
        shown: &[Agent],
        mut list: Vec<Agent>,
        now: Instant,
    ) -> (Vec<Agent>, Option<Instant>) {
        self.raw = list.clone();
        let idle = |a: &Agent| a.status == Status::Idle;
        self.since
            .retain(|id, _| list.iter().any(|a| a.id() == *id && idle(a)));
        let mut next: Option<Instant> = None;
        for a in list.iter_mut().filter(|a| idle(a)) {
            let was = shown
                .iter()
                .any(|s| s.id() == a.id() && s.status == Status::Busy);
            let start = match self.since.get(&a.id()) {
                Some(&t) => t,
                None if was => *self.since.entry(a.id()).or_insert(now),
                None => continue,
            };
            let end = start + HOLD;
            if now < end {
                a.status = Status::Busy;
                next = Some(next.map_or(end, |n| n.min(end)));
            } else {
                self.since.remove(&a.id());
            }
        }
        (list, next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(status: Status) -> Agent {
        Agent {
            host: "hub1".into(),
            pid: 1,
            name: "a".into(),
            cwd: "/p".into(),
            status,
            last: Vec::new(),
        }
    }

    #[test]
    fn a_short_finish_stays_working() {
        let (t0, mut s) = (Instant::now(), Steady::default());
        let busy = vec![agent(Status::Busy)];
        let (shown, until) = s.hold(&busy, vec![agent(Status::Idle)], t0);
        assert_eq!((shown[0].status, until), (Status::Busy, Some(t0 + HOLD)));
        let again = s.hold(&shown, busy.clone(), t0 + Duration::from_secs(1));
        assert_eq!(again, (busy, None), "working again inside the hold");
    }

    #[test]
    fn a_lasting_finish_shows_once_held() {
        let (t0, mut s) = (Instant::now(), Steady::default());
        let busy = vec![agent(Status::Busy)];
        let (shown, _) = s.hold(&busy, vec![agent(Status::Idle)], t0);
        let raw = s.raw.clone();
        let (later, until) = s.hold(&shown, raw, t0 + HOLD);
        assert_eq!((later[0].status, until), (Status::Idle, None));
    }

    #[test]
    fn asking_and_idle_from_idle_pass_through() {
        let (t0, mut s) = (Instant::now(), Steady::default());
        let busy = vec![agent(Status::Busy)];
        let asks = vec![agent(Status::Waiting)];
        assert_eq!(s.hold(&busy, asks.clone(), t0), (asks.clone(), None));
        let idle = vec![agent(Status::Idle)];
        assert_eq!(s.hold(&asks, idle.clone(), t0), (idle, None));
    }
}
