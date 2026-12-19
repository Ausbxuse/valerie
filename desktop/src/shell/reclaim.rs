//! A gone agent's window taken back when the agent returns under a new pid (a demo restart, a
//! resume, a host reboot): matched by host, folder and name as last seen, the window keeps its
//! columns, draft and name instead of a second window being made, and stops showing "ended".
//! A window whose agent ended for good (its machine up, the agent not back within `ENDED`)
//! closes; the shown one once it is left.

use std::cell::RefCell;
use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::Context;
use valerie_proto::AgentId;

use super::super::view::Shell;

/// An agent gone this long from a machine that is up ended (a restart, a dropped tunnel or a
/// resume brings it back sooner).
const ENDED: Duration = Duration::from_secs(10);

thread_local! {
    /// Since when each window's agent has been missing from the list.
    static GONE: RefCell<HashMap<AgentId, Instant>> = RefCell::default();
    /// A look `ENDED` later is on its way.
    static ARMED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

impl Shell {
    /// Windows whose agent is gone re-attach to the same agent listed again under a new pid.
    pub(super) fn reclaim_agents(&mut self, cx: &mut Context<Self>) {
        let state = self.agents.read(cx).state();
        let live: Vec<(AgentId, (String, String))> = (state.list.iter())
            .map(|a| (a.id(), (a.name.clone(), a.cwd.clone())))
            .collect();
        let known = &self.saver.known;
        let moved = self.desks.reclaim(&live, |id| known.get(id).cloned());
        let shown = self.desks.list()[self.desks.at()].agent.clone();
        for (old, new) in moved {
            if let Some(seen) = self.saver.known.get(&old).cloned() {
                self.saver.known.insert(new.clone(), seen);
            }
            let draft = self.saver.drafts.take_draft(&old);
            self.saver.drafts.set_draft(&new, draft);
            if shown.as_ref() == Some(&new) {
                self.agents.update(cx, |v, cx| v.follow(new, cx));
            }
        }
        self.close_ended(cx);
    }

    /// Closes the windows (not the shown one) whose agent has been gone `ENDED` from a machine
    /// that is up; looks again once that time has passed for the newest gone.
    fn close_ended(&mut self, cx: &mut Context<Self>) {
        let state = self.agents.read(cx).state();
        let listed: Vec<AgentId> = state.list.iter().map(|a| a.id()).collect();
        let up = |host: &str| {
            state.hosts.iter().any(|h| h.name == host && h.up)
                || listed.iter().any(|a| a.host == host)
        };
        let missing: Vec<AgentId> = (self.desks.list().iter())
            .filter_map(|d| d.agent.clone())
            .filter(|a| !listed.contains(a) && up(&a.host))
            .collect();
        let now = Instant::now();
        let (ended, wait) = GONE.with_borrow_mut(|gone| {
            gone.retain(|a, _| missing.contains(a));
            for a in &missing {
                gone.entry(a.clone()).or_insert(now);
            }
            let ended: Vec<AgentId> = (gone.iter())
                .filter(|(_, t)| now.duration_since(**t) >= ENDED)
                .map(|(a, _)| a.clone())
                .collect();
            (ended, !gone.is_empty())
        });
        let mut closed = false;
        for a in ended {
            if self.desks.remove_hidden(&a) {
                GONE.with_borrow_mut(|gone| gone.remove(&a));
                closed = true;
            }
        }
        if closed {
            self.session_changed(cx);
            cx.notify();
        }
        if wait && !ARMED.replace(true) {
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(ENDED + Duration::from_millis(200))
                    .await;
                ARMED.set(false);
                let _ = this.update(cx, |this, cx| this.close_ended(cx));
            })
            .detach();
        }
    }
}
