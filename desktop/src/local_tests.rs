//! Tests of `local`: the hub's list and this machine's merged as the hub merges its workers.

use super::*;
use valerie_proto::Status;

fn agent(host: &str, pid: u32) -> Agent {
    Agent {
        host: host.into(),
        pid,
        name: format!("a{pid}"),
        cwd: "/".into(),
        status: Status::Idle,
        last: Vec::new(),
    }
}

fn ev(event: Event) -> Line {
    Line::Event(Box::new(event))
}

fn host(name: &str) -> Host {
    Host {
        name: name.into(),
        up: true,
    }
}

/// The hosts (name, up) and agents (host, pid) the last `Hosts`/`Agents` say.
type Shown = (Vec<(String, bool)>, Vec<(String, u32)>);

fn shown(events: &[Event]) -> Shown {
    let mut seen = (Vec::new(), Vec::new());
    for e in events {
        match e {
            Event::Hosts(h) => seen.0 = h.iter().map(|h| (h.name.clone(), h.up)).collect(),
            Event::Agents(a) => seen.1 = a.iter().map(|a| (a.host.clone(), a.pid)).collect(),
            _ => {}
        }
    }
    seen
}

fn s(v: &[(&str, bool)]) -> Vec<(String, bool)> {
    v.iter().map(|(n, u)| (n.to_string(), *u)).collect()
}

#[test]
fn this_machine_joins_the_hubs_hosts() {
    let mut both = Both::new("desk".into());
    let hosts = vec![host("hub1"), host("gpu-001")];
    assert!(both.take(From::Hub(ev(Event::Hosts(hosts)))).is_empty());
    let hub = vec![agent("hub1", 1), agent("gpu-001", 2)];
    let got = both.take(From::Hub(ev(Event::Agents(hub))));
    assert_eq!(
        shown(&got).0,
        s(&[("hub1", true), ("gpu-001", true), ("desk", false)])
    );
    let mine = vec![agent("", 3)];
    let got = shown(&both.take(From::Here(ev(Event::Agents(mine)))));
    assert_eq!(
        got.0,
        s(&[("hub1", true), ("gpu-001", true), ("desk", true)])
    );
    let pids: Vec<_> = got.1.iter().map(|(h, p)| (h.as_str(), *p)).collect();
    assert_eq!(pids, [("hub1", 1), ("gpu-001", 2), ("desk", 3)]);
}

#[test]
fn a_hub_without_workers_is_named_by_its_agents() {
    let mut both = Both::new("desk".into());
    assert!(both.take(From::Here(Line::Up(true))).is_empty());
    both.take(From::Here(ev(Event::Agents(vec![]))));
    let got = both.take(From::Hub(ev(Event::Agents(vec![agent("hub1", 1)]))));
    assert_eq!(shown(&got).0, s(&[("hub1", true), ("desk", true)]));
}

#[test]
fn this_machine_down_shows_no_agents() {
    let mut both = Both::new("desk".into());
    both.take(From::Hub(ev(Event::Agents(vec![agent("hub1", 1)]))));
    both.take(From::Here(ev(Event::Agents(vec![agent("desk", 3)]))));
    let got = shown(&both.take(From::Here(Line::Up(false))));
    assert_eq!(got.0, s(&[("hub1", true), ("desk", false)]));
    assert_eq!(got.1, [("hub1".to_string(), 1)]);
    assert!(both.take(From::Here(Line::Up(false))).is_empty());
}

#[test]
fn what_the_hub_relays_of_this_machine_is_left_out() {
    let mut both = Both::new("desk".into());
    let hosts = vec![host("hub1"), host("gpu-001"), host("desk")];
    both.take(From::Hub(ev(Event::Hosts(hosts))));
    let hub = vec![agent("hub1", 1), agent("desk", 3)];
    both.take(From::Hub(ev(Event::Agents(hub))));
    let got = shown(&both.take(From::Here(ev(Event::Agents(vec![agent("", 3)])))));
    assert_eq!(
        got.0,
        s(&[("hub1", true), ("gpu-001", true), ("desk", true)])
    );
    let pids: Vec<_> = got.1.iter().map(|(h, p)| (h.as_str(), *p)).collect();
    assert_eq!(pids, [("hub1", 1), ("desk", 3)]);
}
