//! Which agent `Alt-o` goes to: the next one waiting for you.

use valerie_proto::{Agent, AgentId, Status};

/// The next agent after the open one, round the rail, that waits for you.
pub fn waiting(list: &[Agent], open: Option<&AgentId>) -> Option<AgentId> {
    let start = open
        .and_then(|id| list.iter().position(|a| a.id() == *id))
        .map_or(0, |at| at + 1);
    let round = list.iter().cycle().skip(start).take(list.len());
    round
        .filter(|a| open != Some(&a.id()))
        .find(|a| a.status == Status::Waiting)
        .map(Agent::id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn agent(pid: u32, status: Status) -> Agent {
        Agent {
            host: String::new(),
            pid,
            name: format!("a{pid}"),
            cwd: "/".into(),
            status,
            last: Vec::new(),
        }
    }

    fn id(pid: Option<u32>) -> Option<AgentId> {
        pid.map(|pid| agent(pid, Status::Idle).id())
    }

    #[test]
    fn waiting_takes_the_next_one_that_asks() {
        let list = [
            agent(1, Status::Waiting),
            agent(2, Status::Busy),
            agent(3, Status::Waiting),
        ];
        for (open, want) in [
            (None, Some(1)),
            (Some(1), Some(3)),
            (Some(2), Some(3)),
            (Some(3), Some(1)),
        ] {
            assert_eq!(waiting(&list, id(open).as_ref()), id(want), "{open:?}");
        }
        let alone = [agent(1, Status::Waiting), agent(2, Status::Idle)];
        assert_eq!(waiting(&alone, id(Some(1)).as_ref()), None);
    }
}
