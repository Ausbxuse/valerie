//! The status feature's wire types: the account's usage limits, each agent's context and finish
//! (with when the user last saw it), and the server machine's vital signs.

use serde::{Deserialize, Serialize};

use crate::AgentId;

/// One usage window: how much of it is spent and when it starts over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Limit {
    pub used_pct: f32,
    /// Seconds since the Unix epoch; 0 when unknown.
    pub resets_at: i64,
}

/// Claude's 5-hour and weekly limits, as Claude Code's status line last fetched them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Usage {
    pub five_hour: Option<Limit>,
    pub week: Option<Limit>,
    /// When they were fetched, in seconds since the Unix epoch.
    pub fetched_at: i64,
}

/// One agent's context fill and its last finish.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Meter {
    /// The machine it runs on; with `pid`, the agent's identity (`AgentId`).
    pub host: String,
    pub pid: u32,
    /// Tokens in context at its newest model call; 0 when unknown.
    pub context: u64,
    /// The model's context window in tokens.
    pub window: u64,
    /// When it last stopped working, in ms since the Unix epoch; 0 while it works.
    pub done_at: u64,
    /// When the user last opened it (`POST /seen`), in ms since the Unix epoch.
    pub seen_at: u64,
    /// When its state (working, asking, idle) last changed, in ms since the Unix epoch; 0 when
    /// unknown. The phone counts how long it has worked or waited from it.
    #[serde(default)]
    pub since: u64,
    /// When its transcript was last written, in ms since the Unix epoch, to the minute; 0 when
    /// unknown. Working with nothing written for long, it may be stuck.
    #[serde(default)]
    pub active_at: u64,
    /// Its running subagents; none while none runs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subs: Option<Subs>,
}

/// An agent's running subagents (iter-864's SubProgress, the rail tile's bar).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Subs {
    /// Each running one's tool calls so far, oldest first.
    pub tools: Vec<u32>,
    /// The busiest one's task (its call's description).
    pub busiest: String,
    /// When the first of them began, in ms since the Unix epoch.
    pub since_ms: u64,
}

/// A bar segment's soft cap: its fill is tools / (tools + this) (iter-864's `METER_SOFT`).
pub const SUBS_SOFT: f32 = 10.0;

impl Subs {
    /// The bar's one fill: the segments' mean (0..1).
    pub fn fraction(&self) -> f32 {
        let n = self.tools.len().max(1) as f32;
        let each = self
            .tools
            .iter()
            .map(|&t| t as f32 / (t as f32 + SUBS_SOFT));
        each.sum::<f32>() / n
    }
}

impl Meter {
    /// Finished and not yet seen.
    pub fn unread(&self) -> bool {
        self.done_at > 0 && self.done_at > self.seen_at
    }
}

/// Everything the status bar and the rail's marks show (`GET /status`), on connect and on each
/// change.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Report {
    pub usage: Option<Usage>,
    pub meters: Vec<Meter>,
}

impl Report {
    pub fn meter(&self, id: &AgentId) -> Option<&Meter> {
        self.meters
            .iter()
            .find(|m| m.pid == id.pid && m.host == id.host)
    }
}

/// `POST /seen`: the user opened this agent now.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Seen {
    pub host: String,
    pub pid: u32,
}

#[cfg(test)]
mod tests {
    use super::Meter;

    #[test]
    fn unread_is_finished_after_the_last_look() {
        for (done_at, seen_at, want) in [(0, 0, false), (5, 0, true), (5, 5, false), (5, 9, false)]
        {
            let m = Meter {
                done_at,
                seen_at,
                ..Meter::default()
            };
            assert_eq!(m.unread(), want, "{done_at} {seen_at}");
        }
    }
}
