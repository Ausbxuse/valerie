//! The status feature on the desktop: follows `GET /status` (usage limits, agents' context and
//! finishes), reads this machine's vital signs at iter-864's cadence and keeps the CPU graph's
//! loads and the tooltip cards' further readings, ticks the clock once a minute (each report and minute also re-reads whether this
//! machine's NVIDIA card is awake), and marks an opened agent seen (`POST /seen`).

pub mod bar;
pub mod bar_agents;
mod card;
mod card_graph;
mod cards;
mod clock;
mod detail;
pub mod egpu;
pub mod fit;
pub mod format;
pub mod machine;
mod net;
mod procs;
pub mod ring;
pub mod tween;

use std::rc::Rc;

use gpui::{Context, Task};
use valerie_proto::status::{Report, Seen};
use valerie_proto::{AgentId, Event, routes};

use crate::client;

/// Only the agent report changes rail dots and subagent counts.
pub struct ReportChanged;
impl gpui::EventEmitter<ReportChanged> for Status {}

pub struct Status {
    pub report: Report,
    /// The hub's report and this machine's own server's (its agents: hub1 can't reach them),
    /// merged into `report`.
    hub: Report,
    here: Report,
    /// This machine's readings ([`machine`]).
    pub vitals: machine::Vitals,
    /// The CPU's busy percents, oldest first (`size::SPARK_N` at most).
    pub spark: Vec<u8>,
    /// Their system parts, alongside.
    pub sys_spark: Vec<u8>,
    /// The tooltip cards' further readings ([`detail`]).
    pub detail: Rc<detail::Detail>,
    /// The finish last marked seen per agent, so a finish is posted once.
    posted: Vec<(AgentId, u64)>,
    /// desk's NVIDIA card is awake (the eGPU tag), read on each report and minute.
    pub egpu: bool,
    /// The rings and the battery easing to new readings.
    pub eased: tween::Eased,
    _follow: Task<()>,
    _follow_here: Option<Task<()>>,
    _clock: Task<()>,
    _sample: Task<()>,
    /// The shared clipboard, followed while the window is up (`crate::clip`).
    _clip: Task<()>,
}

impl Status {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Status {
            report: Report::default(),
            vitals: machine::Vitals::default(),
            spark: Vec::new(),
            sys_spark: Vec::new(),
            detail: Rc::default(),
            hub: Report::default(),
            here: Report::default(),
            posted: Vec::new(),
            egpu: egpu::awake(),
            eased: Default::default(),
            _follow: follow(cx),
            _follow_here: follow_here(cx),
            _clock: clock(cx),
            _sample: sample(cx),
            _clip: crate::clip::follow(cx),
        }
    }

    /// The agent on screen: a finish it shows unread is marked seen on the server.
    pub fn visit(&mut self, open: Option<&AgentId>) {
        let Some(id) = open else {
            return;
        };
        let Some(m) = self.report.meter(id) else {
            return;
        };
        let done_at = m.done_at;
        if !m.unread() || self.posted.contains(&(id.clone(), done_at)) {
            return;
        }
        self.posted.retain(|(was, _)| was != id);
        self.posted.push((id.clone(), done_at));
        let body = serde_json::to_value(Seen {
            host: id.host.clone(),
            pid: id.pid,
        })
        .expect("seen serializes");
        let path = id.route(routes::SEEN);
        std::thread::spawn(move || client::post(&path, body));
    }
}

fn follow(cx: &mut Context<Status>) -> Task<()> {
    client::stream(routes::STATUS.into(), cx, |s, event, cx| {
        if let Event::Status(report) = event {
            s.hub = report;
            s.merged(cx);
        }
    })
}

/// This machine's own server's report: its agents' finishes, seen marks and meters.
fn follow_here(cx: &mut Context<Status>) -> Option<Task<()>> {
    crate::local::base()?;
    let path = routes::on(&crate::term::link::this_machine(), routes::STATUS);
    Some(client::stream(path, cx, |s, event, cx| {
        if let Event::Status(report) = event {
            s.here = report;
            s.merged(cx);
        }
    }))
}

impl Status {
    /// The hub's report with this machine's agents' meters from its own server.
    fn merged(&mut self, cx: &mut Context<Self>) {
        let report = merge(&self.hub, &self.here);
        let egpu = egpu::awake();
        if report == self.report && self.egpu == egpu {
            return;
        }
        if report != self.report {
            self.report = report;
            cx.emit(ReportChanged);
        }
        self.egpu = egpu;
        cx.notify();
    }
}

/// `hub`'s report, its meters for agents on `here`'s machine replaced by `here`'s; the usage the
/// hub's, else this machine's.
pub fn merge(hub: &Report, here: &Report) -> Report {
    let mine = |m: &valerie_proto::status::Meter| here.meters.iter().any(|h| h.host == m.host);
    let meters = (hub.meters.iter().filter(|m| !mine(m)))
        .chain(&here.meters)
        .cloned()
        .collect();
    Report {
        usage: hub.usage.or(here.usage),
        meters,
    }
}

/// Redraws the clock as each minute turns.
fn clock(cx: &mut Context<Status>) -> Task<()> {
    cx.spawn(async move |this, cx| {
        loop {
            let secs = chrono::Local::now().timestamp().rem_euclid(60) as u64;
            let wait = std::time::Duration::from_secs(60 - secs);
            cx.background_executor().timer(wait).await;
            let tick = |s: &mut Status, cx: &mut Context<Status>| {
                s.egpu = egpu::awake();
                cx.notify();
            };
            if this.update(cx, tick).is_err() {
                return;
            }
        }
    })
}

impl Status {
    /// A reading: the graph steps on each CPU sample (the first fills it); a redraw only when
    /// what shows changed.
    fn take(&mut self, v: machine::Vitals, d: detail::Detail, cx: &mut Context<Self>) {
        if let Some(b) = v.busy {
            let s = v.sys.unwrap_or(0).min(b);
            step(&mut self.spark, b);
            step(&mut self.sys_spark, s);
        }
        let moved = v.busy.is_some() || v != self.vitals;
        self.vitals = v;
        // read when a card opens: the next redraw carries it, never one of its own
        if d != *self.detail {
            self.detail = Rc::new(d);
        }
        if moved {
            cx.notify();
        }
    }
}

/// A graph's next reading (the first fills it).
fn step(graph: &mut Vec<u8>, v: u8) {
    let n = crate::theme::size::SPARK_N;
    if graph.is_empty() {
        *graph = vec![v; n];
    } else {
        graph.push(v);
        let over = graph.len().saturating_sub(n);
        graph.drain(..over);
    }
}

/// iter-864's cadence: the CPU and temperature each second while the window is (or was in the
/// last minute) active, else every 5 s; the network every second CPU read; memory and the
/// battery every 5 s, 10 s on battery. Reads run off the UI thread.
fn sample(cx: &mut Context<Status>) -> Task<()> {
    use std::time::{Duration, Instant};
    cx.spawn(async move |this, cx| {
        let mut m = machine::Machine::discover();
        let (mut v, mut ticks) = (machine::Vitals::default(), 0u64);
        let mut d = detail::Detail::default();
        let (mut next_slow, mut looked_at) = (Instant::now(), Instant::now());
        loop {
            let now = Instant::now();
            let slow = now >= next_slow;
            let (net, prev) = (ticks.is_multiple_of(2), v);
            let read = cx.background_executor().spawn(async move {
                let v = m.sample(prev, &mut d, net, slow);
                (m, v, d)
            });
            (m, v, d) = read.await;
            ticks += 1;
            if slow {
                let s = if machine::Machine::on_battery(&v) {
                    10
                } else {
                    5
                };
                next_slow = now + Duration::from_secs(s);
            }
            if cx.update(|app| app.active_window().is_some()) {
                looked_at = Instant::now();
            }
            let shown = d.clone();
            if this.update(cx, |s, cx| s.take(v, shown, cx)).is_err() {
                return;
            }
            let dim = looked_at.elapsed() >= Duration::from_secs(60);
            let every = Duration::from_secs(if dim { 5 } else { 1 });
            cx.background_executor().timer(every).await;
        }
    })
}

#[cfg(test)]
mod merge_tests {
    use super::merge;
    use valerie_proto::status::{Meter, Report};

    fn meter(host: &str, pid: u32, done_at: u64) -> Meter {
        Meter {
            host: host.into(),
            pid,
            done_at,
            ..Meter::default()
        }
    }

    #[test]
    fn this_machines_agents_come_from_its_own_server() {
        let hub = Report {
            usage: None,
            meters: vec![meter("hub1", 1, 5), meter("desk", 2, 0)],
        };
        let here = Report {
            usage: None,
            meters: vec![meter("desk", 2, 9), meter("desk", 3, 7)],
        };
        let got: Vec<(String, u32, u64)> = (merge(&hub, &here).meters.into_iter())
            .map(|m| (m.host, m.pid, m.done_at))
            .collect();
        let want = [("hub1", 1, 5), ("desk", 2, 9), ("desk", 3, 7)];
        let want: Vec<(String, u32, u64)> = want
            .iter()
            .map(|(h, p, d)| (h.to_string(), *p, *d))
            .collect();
        assert_eq!(got, want, "desk's from desk, finished and unread");
        assert_eq!(merge(&hub, &Report::default()).meters.len(), 2);
    }
}
