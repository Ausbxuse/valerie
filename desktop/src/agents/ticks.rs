//! The thread's wake: when the live line's or the question's words change, or a turn's
//! `starting` runs out. (The "Working" shimmer steps on the marks' clock, `mover`.)

use std::time::SystemTime;

use gpui::Context;

use super::live;
use super::view::AgentsView;

impl AgentsView {
    /// While a turn runs, wakes when the live line's words change (at 30 s, then each minute);
    /// while it asks, when the question's age does; when a turn's `starting` runs out.
    pub(super) fn tick(&mut self, cx: &mut Context<Self>) {
        let (now, s) = (SystemTime::now(), &self.state);
        let age = (s.ask.as_ref()).and_then(|a| super::ask::next_minute(a.since_ms, now));
        let busy = s.working.map(|w| live::next_change(live::elapsed(&w, now)));
        let ends = s.starting_ends().and_then(|t| t.duration_since(now).ok());
        let Some(wait) = age.or(busy).or(ends) else {
            return self.tick = None;
        };
        self.tick = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| {
                this.refresh();
                this.sync_busy(cx);
                this.tick(cx);
                cx.notify();
            });
        }));
    }
}
