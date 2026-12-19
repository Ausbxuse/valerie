//! The agent list into the view with finishes held (`steady`): a held list is shown again as
//! the server sent it once its hold ends.

use std::time::Instant;

use gpui::{Context, Task};
use valerie_proto::{Event, routes};

use super::steady::Steady;
use super::view::AgentsView;
use crate::client;

/// The agent list stream, its held finishes, and the wake at the next hold's end.
pub struct Listed {
    steady: Steady,
    wake: Option<Task<()>>,
    _stream: Task<()>,
}

impl Listed {
    pub fn start(cx: &mut Context<AgentsView>) -> Self {
        Listed {
            steady: Steady::default(),
            wake: None,
            _stream: client::stream(routes::AGENTS.into(), cx, AgentsView::listed),
        }
    }
}

impl AgentsView {
    fn listed(&mut self, event: Event, cx: &mut Context<Self>) {
        let Event::Agents(list) = event else {
            return self.apply(event, cx);
        };
        let now = Instant::now();
        let (shown, next) = self.listed.steady.hold(&self.state.list, list, now);
        self.listed.wake = next.map(|at| {
            cx.spawn(async move |this, cx| {
                let wait = at.saturating_duration_since(now);
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| {
                    let raw = this.listed.steady.raw.clone();
                    this.listed(Event::Agents(raw), cx)
                });
            })
        });
        self.apply(Event::Agents(shown), cx);
    }
}
