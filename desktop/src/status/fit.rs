//! A narrow system bar (iter-864's bbarfit and topbar-fit): what it gives up, in order, so the host
//! tabs, the minimap's pill and the status corner never overlap. First the battery's watts, then
//! the host tabs' names (the number and the dot stay); only then the corner drops modules in
//! [`DROP_ORDER`]; the clock and any module that must stay (the battery low, the eGPU awake, the
//! usage or the context at 80 %) always show. Each module's width is its fixed slots', so the fit
//! is decided before anything is laid out. Pure.

use valerie_proto::{Agent, AgentId, Status as Run};

use super::Status;
use crate::theme::size;

/// The corner's modules, in the order they show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wid {
    Agents,
    Gpu,
    Cpu,
    Net,
    Ctx,
    Usage,
    Bat,
    Time,
}

/// A module the corner would show: its width and whether it must stay.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Want {
    pub wid: Wid,
    pub w: f32,
    pub keep: bool,
}

/// What a short bar gives up before any module is dropped (iter-864's `Compact`; its usage bars
/// went with its usage plate: the ring has none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Compact {
    /// The battery's watts under its percent.
    pub bat_detail: bool,
    /// The host tabs' names.
    pub tab_names: bool,
}

impl Compact {
    pub const FULL: Compact = Compact {
        bat_detail: true,
        tab_names: true,
    };
}

/// The compactions, least first: the host tabs' names go before the battery's watts (the user
/// reads the watts; iter-864 dropped them first).
pub const LEVELS: [Compact; 3] = [
    Compact::FULL,
    Compact {
        bat_detail: true,
        tab_names: false,
    },
    Compact {
        bat_detail: false,
        tab_names: false,
    },
];

/// What a narrow corner drops first (iter-864's, without its Codex plate and the 5-hour reset).
pub const DROP_ORDER: [Wid; 7] = [
    Wid::Net,
    Wid::Ctx,
    Wid::Cpu,
    Wid::Agents,
    Wid::Gpu,
    Wid::Usage,
    Wid::Bat,
];

/// The least clear space between the pill and what is beside it (iter-864's `TAB_GAP`).
pub const CLEAR: f32 = 16.0;

/// What the bar knows that the fit needs (px): its width, the host tabs with their names and
/// without (0: no tabs), the pill at its narrowest (0: none).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FitIn {
    pub bar_w: f32,
    pub tabs_full: f32,
    pub tabs_short: f32,
    pub pill_min: f32,
}

/// The room on a bar `bar_w` wide between the tabs on its left and `right` px on its right, each
/// `CLEAR` away from it (the pill's; the corner's, with the pill at its narrowest).
pub fn room(bar_w: f32, tabs: f32, right: f32) -> f32 {
    bar_w - 2.0 * (size::BAR_SIDE() + CLEAR) - tabs - right
}

impl FitIn {
    /// The room left to the corner with the tabs `c` gives.
    pub fn budget(&self, c: Compact) -> f32 {
        let tabs = if c.tab_names {
            self.tabs_full
        } else {
            self.tabs_short
        };
        room(self.bar_w, tabs, self.pill_min)
    }
}

/// The least compaction under which the tabs, the pill at its narrowest and every module of
/// `wants` fit the bar; the most compact when none does (then [`fit_corner`] drops modules).
/// The modules are as wide at every level: the watts leave their slot empty, as iter-864's.
pub fn fit_compact(f: FitIn, wants: &[Want]) -> Compact {
    let all: Vec<Wid> = wants.iter().map(|x| x.wid).collect();
    let fits = |c: &Compact| corner_w(wants, &all) <= f.budget(*c);
    LEVELS
        .into_iter()
        .find(fits)
        .unwrap_or(LEVELS[LEVELS.len() - 1])
}

/// The corner's width with the modules `shown`, the corner's gap between each two.
pub fn corner_w(wants: &[Want], shown: &[Wid]) -> f32 {
    let ws: Vec<f32> = (wants.iter())
        .filter(|w| shown.contains(&w.wid))
        .map(|w| w.w)
        .collect();
    ws.iter().sum::<f32>() + ws.len().saturating_sub(1) as f32 * size::ST_GROUP_GAP()
}

/// The modules that show in `budget` px: the rest drop in [`DROP_ORDER`] until it fits; the ones
/// that must stay always show.
pub fn fit_corner(wants: &[Want], budget: f32) -> Vec<Wid> {
    let mut shown: Vec<Wid> = wants.iter().map(|w| w.wid).collect();
    for d in DROP_ORDER {
        if corner_w(wants, &shown) <= budget {
            break;
        }
        if wants.iter().any(|w| w.wid == d && !w.keep) {
            shown.retain(|w| *w != d);
        }
    }
    shown
}

/// The agents' groups: working, asking, finished unread, and the subagents at work under them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub work: usize,
    pub asks: usize,
    pub done: usize,
    pub subs: usize,
}

impl Counts {
    pub fn of(list: &[Agent], report: &valerie_proto::status::Report) -> Counts {
        let n = |s: Run| list.iter().filter(|a| a.status == s).count();
        let unread = |a: &&Agent| report.meter(&a.id()).is_some_and(|m| m.unread());
        let done = (list.iter())
            .filter(|a| a.status == Run::Idle)
            .filter(unread)
            .count();
        let subs = (report.meters.iter())
            .filter_map(|m| m.subs.as_ref())
            .map(|s| s.tools.len())
            .sum();
        Counts {
            work: n(Run::Busy),
            asks: n(Run::Waiting),
            done,
            subs,
        }
    }

    /// The groups drawn (key, count), in order; the working one also for its subagents alone.
    pub fn groups(&self) -> Vec<(&'static str, usize)> {
        let all = [
            ("work", self.work),
            ("asks", self.asks),
            ("done", self.done),
        ];
        (all.into_iter())
            .filter(|g| g.1 > 0 || (g.0 == "work" && self.subs > 0))
            .collect()
    }
}

#[path = "fit_widths.rs"]
mod widths;
pub use widths::*;

/// The modules the corner would show now, with their widths (status/bar.rs `right` draws them).
pub fn wants(list: &[Agent], shown: Option<&AgentId>, status: &Status) -> Vec<Want> {
    let (report, v) = (&status.report, status.vitals);
    let mut out = Vec::new();
    let mut push = |wid, w, keep| out.push(Want { wid, w, keep });
    let counts = Counts::of(list, report);
    if !counts.groups().is_empty() {
        push(Wid::Agents, agents_w(&counts), false);
    }
    if status.egpu {
        push(Wid::Gpu, gpu_w(), true);
    }
    if !status.spark.is_empty() || v.mem.is_some() {
        push(Wid::Cpu, cpu_w(), false);
    }
    if super::format::net_shown(&v) {
        push(Wid::Net, net_w(), false);
    }
    if let Some(m) = shown
        .and_then(|id| report.meter(id))
        .filter(|m| m.context > 0)
    {
        let hot = super::format::pct(m.context, m.window.max(1)) >= size::CTX_HOT;
        push(Wid::Ctx, ctx_w(), hot);
    }
    if let Some(five) = report.usage.and_then(|u| u.five_hour) {
        push(Wid::Usage, usage_w(), five.used_pct >= 80.0);
    }
    if let Some(b) = v.battery {
        push(Wid::Bat, bat_w(), b.low());
    }
    push(Wid::Time, clock_w(), true);
    out
}

#[cfg(test)]
#[path = "fit_tests.rs"]
mod tests;
#[cfg(test)]
pub(crate) use tests::demo as wants_demo;
