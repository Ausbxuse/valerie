//! Rearranging the rail: a tile dragged and dropped (Escape, or a drop off the rail, puts it
//! back) or `Alt-Shift-q`… moves a window to another place; an agent's window moves its tmux
//! window too (`POST /agents/{pid}/move`, beside the nearest agent's window), and the rail holds
//! the new order until the server's list shows it (tmux stays the source of truth).

use std::time::{Duration, Instant};

use gpui::{AppContext, Context, IntoElement, Render, Window, div};
use valerie_proto::{AgentId, routes};

use super::rail_drag::Drag;
use super::view::Shell;

/// How long the rail keeps a moved window's place while the server's list doesn't show it yet.
const HOLD: Duration = Duration::from_secs(3);

/// What a lifted tile carries in gpui's drag.
pub struct RailDrag;

/// gpui's drawing of the dragged thing: nothing (the rail draws the tile itself).
pub struct Ghost;

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

/// A move sent to the server: the order its machine's agents should come back in.
pub struct Hold {
    want: Vec<AgentId>,
    until: Instant,
}

impl Hold {
    /// Whether the rail still keeps its own order for `listed` (the server's list).
    pub fn holds(&self, listed: &[AgentId]) -> bool {
        let now: Vec<&AgentId> = listed.iter().filter(|a| self.want.contains(a)).collect();
        now != self.want.iter().collect::<Vec<_>>() && Instant::now() < self.until
    }
}

/// An agent window's move in tmux: the listed agent on its machine nearest above it (to go
/// after) else below (to go before), and its machine's agents in the rail's new order.
struct Beside {
    agent: AgentId,
    other: AgentId,
    after: bool,
    want: Vec<AgentId>,
}

impl Shell {
    /// A tile lifted at place `slot` of the rail, the pointer at height `y`.
    pub(super) fn rail_lift(&mut self, slot: usize, y: f32, cx: &mut Context<Self>) {
        let ids = self.rail_windows().into_iter();
        let ids = ids.map(|i| self.desks.list()[i].id()).collect();
        self.rail_drag = Some(Drag::new(ids, slot, y));
        cx.notify();
    }

    pub(super) fn rail_move(&mut self, y: f32, cx: &mut Context<Self>) {
        if let Some(drag) = self.rail_drag.as_mut() {
            drag.point_at(y);
            cx.notify();
        }
    }

    /// Escape while a tile is held: it goes back.
    pub(super) fn rail_cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let held = self.rail_drag.take().is_some();
        if held {
            cx.stop_active_drag(window);
            cx.notify();
        }
        held
    }

    /// The tile let go on the rail: its window moves to the place it is over; barely moved, a
    /// click (its window shown).
    pub(super) fn rail_drop(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drag) = self.rail_drag.take() else {
            return;
        };
        let place = |id: u64| self.desks.list().iter().position(|d| d.id() == id);
        let from = place(drag.ids[drag.from]);
        let to = place(drag.ids[drag.to(super::deskrail::step())]);
        match (from, to) {
            (Some(from), _) if !drag.moved() => self.go_desk(from, window, cx),
            (Some(from), Some(to)) => self.place_window(from, to, cx),
            _ => cx.notify(),
        }
    }

    /// Window `from` to place `to` on the rail; an agent's window takes its tmux window along.
    pub(super) fn place_window(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        if !self.desks.move_desk(from, to) {
            return cx.notify();
        }
        self.session_changed(cx);
        cx.notify();
        let Some(b) = self.beside(to, cx) else {
            return;
        };
        self.rail_hold = Some(Hold {
            want: b.want,
            until: Instant::now() + HOLD,
        });
        let path = b.agent.route(&routes::move_window(b.agent.pid));
        let body = serde_json::json!({ "to": b.other.pid, "after": b.after });
        let sent = cx.background_spawn(async move { crate::client::post(&path, body) });
        cx.spawn(async move |this, cx| {
            let Err(why) = sent.await else {
                return;
            };
            eprintln!("valerie: move window: {why}");
            let _ = this.update(cx, |this, cx| {
                this.rail_hold = None;
                this.follow_tmux(cx);
            });
        })
        .detach();
    }

    /// Where the agent window at place `at` goes in tmux.
    fn beside(&self, at: usize, cx: &gpui::App) -> Option<Beside> {
        let list = &self.agents.read(cx).state().list;
        let sessions = self.sessions();
        let desks = self.desks.list();
        let agent = desks[at].agent.clone()?;
        let mate = |i: &usize| {
            let a = desks[*i].agent.as_ref()?;
            let live = a.host == agent.host && list.iter().any(|l| l.id() == *a);
            (live && sessions[*i] == sessions[at]).then(|| a.clone())
        };
        let up = (0..at).rev().find_map(|i| mate(&i)).map(|a| (a, true));
        let down = || (at + 1..desks.len()).find_map(|i| mate(&i).map(|a| (a, false)));
        let (other, after) = up.or_else(down)?;
        let want = (0..desks.len()).filter_map(|i| mate(&i)).collect();
        Some(Beside {
            agent,
            other,
            after,
            want,
        })
    }
}
