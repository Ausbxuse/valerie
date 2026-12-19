//! Tests of `desks`: switching, adding, closing, moving, adopting, and the `Alt-o` chain.

use super::*;

fn id(pid: u32) -> AgentId {
    AgentId {
        host: String::new(),
        pid,
    }
}

/// Desks for agents 1, 2, 3 whose columns are named after them; desk 1 shown.
fn three() -> (Desks<String>, String) {
    let mut desks = Desks::new(Some(id(1)));
    let mut live = "one".to_string();
    desks.add(id(2), "two".into(), &mut live);
    desks.add(id(3), "three".into(), &mut live);
    desks.go(0, &mut live);
    (desks, live)
}

fn order(desks: &Desks<String>) -> Vec<u32> {
    desks
        .list()
        .iter()
        .map(|d| d.agent.as_ref().unwrap().pid)
        .collect()
}

#[test]
fn a_switch_swaps_the_columns() {
    let (mut desks, mut live) = three();
    assert_eq!((order(&desks), live.as_str()), (vec![1, 2, 3], "one"));
    for (to, moved, at, shown) in [
        (2, true, 2, "three"),
        (2, false, 2, "three"),
        (9, false, 2, "three"),
        (1, true, 1, "two"),
        (0, true, 0, "one"),
    ] {
        assert_eq!(desks.go(to, &mut live), moved, "{to}");
        assert_eq!((desks.at(), live.as_str()), (at, shown), "{to}");
    }
    assert_eq!(desks.list()[0].park, "", "the shown desk parks nothing");
    assert_eq!(desks.list()[2].park, "three");
}

#[test]
fn a_new_desk_comes_after_the_last() {
    let (mut desks, mut live) = three();
    desks.add(id(4), "four".into(), &mut live);
    assert_eq!((order(&desks), desks.at()), (vec![1, 2, 3, 4], 3));
    assert_eq!(live, "four");
    assert_eq!(desks.list()[0].park, "one");
    assert_eq!(desks.find(&id(3)), Some(2));
    assert_eq!(desks.find(&id(9)), None);
}

#[test]
fn the_desk_before_is_the_one_shown_last() {
    let (mut desks, mut live) = three();
    assert_eq!(desks.before(), Some(2));
    desks.go(1, &mut live);
    assert_eq!(desks.before(), Some(0));
    let back = desks.before().unwrap();
    desks.go(back, &mut live);
    assert_eq!(
        (desks.at(), desks.before(), live.as_str()),
        (0, Some(1), "one")
    );
}

#[test]
fn a_close_goes_back_to_the_desk_before() {
    let (mut desks, mut live) = three();
    desks.go(2, &mut live);
    assert_eq!(desks.close(&mut live, |_| true), Some("three".into()));
    assert_eq!(
        (order(&desks), desks.at(), live.as_str()),
        (vec![1, 2], 0, "one")
    );
    // none shown before: the left neighbour
    desks.go(1, &mut live);
    desks.close(&mut live, |_| true);
    assert_eq!((order(&desks), live.as_str()), (vec![1], "one"));
    assert_eq!(
        desks.close(&mut live, |_| true),
        None,
        "the last desk stays"
    );
}

#[test]
fn a_close_lands_on_the_latest_desk_on_its_host() {
    let (mut desks, mut live) = three();
    for at in [1, 2] {
        desks.go(at, &mut live);
        desks.set_host(Some("hub1".into()));
    }
    desks.go(0, &mut live);
    desks.go(2, &mut live);
    let hub1 = |d: &Desk<String>| d.host.as_deref() == Some("hub1");
    desks.close(&mut live, hub1);
    assert_eq!(
        (desks.at(), live.as_str()),
        (1, "two"),
        "not one, shown later"
    );
    desks.close(&mut live, hub1);
    assert_eq!(live, "one", "none on its host: the latest");
}

/// iter-864's close_target: after the desk before, the nearest on the host, left before right.
#[test]
fn a_close_falls_to_the_nearest_desk_on_its_host() {
    let (mut desks, mut live) = three();
    desks.add(id(4), "four".into(), &mut live);
    for at in [0, 2] {
        desks.go(at, &mut live);
        desks.set_host(Some("hub1".into()));
    }
    desks.go(1, &mut live);
    desks.go(0, &mut live);
    let hub1 = |d: &Desk<String>| d.host.as_deref() == Some("hub1");
    desks.close(&mut live, hub1);
    assert_eq!(
        live, "three",
        "two, shown before, is not on hub1; three is, on the right"
    );
}

#[test]
fn a_desk_moves_to_a_place() {
    for (to, want, at) in [
        (2, vec![2, 3, 1], 2),
        (9, vec![2, 3, 1], 2),
        (1, vec![2, 1, 3], 1),
        (0, vec![1, 2, 3], 0),
    ] {
        let (mut desks, mut live) = three();
        assert_eq!(desks.move_to(to), to != 0, "{to}");
        assert_eq!((order(&desks), desks.at()), (want, at), "{to}");
        assert_eq!(live, "one");
        desks.go(0, &mut live);
    }
}

#[test]
fn every_agent_gets_a_window_and_the_empty_first_one_takes_the_first() {
    let id = |pid| AgentId {
        host: "hub1".into(),
        pid,
    };
    let mut desks: Desks<u8> = Desks::new(None);
    assert_eq!(desks.adopt(&[id(1), id(2), id(3)], || 9), Some(id(1)));
    let agents: Vec<_> = desks.list().iter().map(|d| d.agent.clone()).collect();
    assert_eq!(agents, [Some(id(1)), Some(id(2)), Some(id(3))]);
    assert_eq!(desks.adopt(&[id(2), id(4)], || 9), None);
    assert_eq!(desks.list().len(), 4);
    assert_eq!(desks.at(), 0);
}

#[test]
fn alt_shift_o_goes_back_to_where_the_alt_o_chain_began() {
    let (mut desks, mut live) = three();
    assert!(desks.visit(1, &mut live));
    assert!(desks.visit(2, &mut live));
    assert_eq!(live, "three");
    assert!(desks.back_to_origin(&mut live), "the chain keeps its start");
    assert_eq!((desks.at(), live.as_str()), (0, "one"));
    assert!(!desks.back_to_origin(&mut live), "no chain to go back from");
    // any other switch ends the chain
    desks.visit(1, &mut live);
    desks.go(2, &mut live);
    assert!(!desks.back_to_origin(&mut live));
    assert_eq!(desks.at(), 2);
}

#[test]
fn a_window_without_an_agent_is_never_taken() {
    let (mut desks, mut live) = three();
    desks.add_bare("/src/proj".into(), "shell".into(), &mut live);
    assert_eq!(
        (desks.at(), desks.dir(), live.as_str()),
        (3, Some("/src/proj"), "shell")
    );
    desks.set_agent(id(7));
    assert_eq!(desks.adopt(&[id(8)], String::new), None);
    assert_eq!(desks.list()[3].agent, None, "no agent takes it");
    assert_eq!(desks.find(&id(8)), Some(4));
    // nor does the shown desk take one another desk has (an agent has one window)
    desks.go(0, &mut live);
    desks.set_agent(id(2));
    assert_eq!((desks.find(&id(1)), desks.find(&id(2))), (Some(0), Some(1)));
}

/// The hub's agents arrive in more than one list (hub1 first, gpu-001 later): every restored
/// window stays, an absent agent's too.
#[test]
fn restored_windows_stay_while_their_agents_arrive_in_parts() {
    let gpu = |pid| AgentId {
        host: "gpu-001".into(),
        pid,
    };
    let (mut desks, mut live) = three();
    desks.insert(Some(gpu(9)), None, "gpu".into(), &mut live);
    desks.insert(None, Some("/src/proj".into()), "shell".into(), &mut live);
    assert_eq!(desks.adopt(&[id(1), id(2)], String::new), None);
    assert_eq!(desks.list().len(), 5);
    assert_eq!(desks.adopt(&[gpu(9), id(4)], String::new), None);
    let agents: Vec<_> = (desks.list().iter())
        .map(|d| d.agent.as_ref().map(|a| a.pid))
        .collect();
    assert_eq!(
        agents,
        vec![Some(1), Some(2), Some(3), Some(9), None, Some(4)]
    );
}

fn on(host: &str, pid: u32) -> AgentId {
    AgentId {
        host: host.into(),
        pid,
    }
}

/// Desks for six agents on hub1 (pids 1–6), named a–f, each with its own columns.
fn six() -> (Desks<String>, String, impl Fn(&AgentId) -> Option<String>) {
    let mut desks = Desks::new(Some(on("hub1", 1)));
    let mut live = "cols-1".to_string();
    for pid in 2..=6 {
        desks.insert(
            Some(on("hub1", pid)),
            None,
            format!("cols-{pid}"),
            &mut live,
        );
    }
    let was =
        |id: &AgentId| (id.pid < 100).then(|| ((b'a' + id.pid as u8 - 1) as char).to_string());
    (desks, live, was)
}

/// The world restarts three times with new pids: the same six windows, the same columns.
#[test]
fn agents_back_under_new_pids_take_their_windows_back() {
    let (mut desks, live, _) = six();
    let mut names: std::collections::HashMap<AgentId, String> = std::collections::HashMap::new();
    for pid in 1..=6 {
        names.insert(on("hub1", pid), format!("{pid}"));
    }
    for round in 1..=3u32 {
        let list: Vec<(AgentId, String)> = (1..=6)
            .map(|n| (on("hub1", round * 100 + n), format!("{n}")))
            .collect();
        let moved = desks.reclaim(&list, |id| names.get(id).cloned());
        assert_eq!(moved.len(), 6, "round {round}");
        for (id, n) in &list {
            names.insert(id.clone(), n.clone());
        }
        let ids: Vec<AgentId> = list.iter().map(|(id, _)| id.clone()).collect();
        assert_eq!(desks.adopt(&ids, String::new), None);
        assert_eq!(desks.list().len(), 6);
        let pids: Vec<u32> = (desks.list().iter())
            .map(|d| d.agent.as_ref().unwrap().pid)
            .collect();
        assert_eq!(pids, (1..=6).map(|n| round * 100 + n).collect::<Vec<_>>());
    }
    assert_eq!(live, "cols-6");
    assert_eq!(desks.list()[0].park, "cols-1");
}

/// Two hosts arrive in two lists; a same-named agent on another host never takes a window, nor
/// does a live agent's window change hands, and each window is taken once.
#[test]
fn reclaim_matches_host_and_name_once() {
    let (mut desks, mut live, was) = six();
    desks.insert(Some(on("gpu-001", 7)), None, "gpu".into(), &mut live);
    let was = |id: &AgentId| match id.host.as_str() {
        "gpu-001" => Some("g".to_string()),
        _ => was(id),
    };
    let hub1 = [(on("hub1", 2), "b".into()), (on("hub1", 101), "a".into())];
    let hub12 = [(on("hub1", 102), "a".to_string())];
    assert_eq!(
        desks.reclaim(&hub1, was),
        vec![(on("hub1", 1), on("hub1", 101))]
    );
    assert_eq!(desks.reclaim(&hub12, was), vec![], "desk 1 already taken");
    let gpu = [
        (on("gpu-001", 107), "g".to_string()),
        (on("hub1", 108), "g".into()),
    ];
    assert_eq!(
        desks.reclaim(&gpu, was),
        vec![(on("gpu-001", 7), on("gpu-001", 107))]
    );
    assert_eq!(desks.list().len(), 7);
}
