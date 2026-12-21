//! Sending the composer's words: one message on its way at a time; words typed meanwhile are
//! held (shown queued) and sent in turn once it lands; a refused send comes back to the
//! composer with its reason on the bubble, and the resend replaces that bubble.

use std::sync::Arc;

use gpui::{AppContext, Context};
use valerie_proto::AgentId;

use super::attachments::model::Draft;
use super::attachments::remote;
use super::state::Do;
use super::view::AgentsView;

/// A held message's pictures and the draft it came from, by its words.
pub type Held = (String, Vec<Arc<Vec<u8>>>, Draft);

impl AgentsView {
    /// Carries out what `state::Agents::submit` decided for these words (`text`).
    pub(super) fn dispatch(
        &mut self,
        todo: Do,
        text: String,
        images: Vec<Arc<Vec<u8>>>,
        kept: Draft,
        cx: &mut Context<Self>,
    ) {
        match todo {
            Do::Send(id, text) => self.deliver(id, text, images, cx, kept),
            Do::Hold => {
                self.outbox.push((text, images, kept));
                self.refresh();
                cx.notify();
            }
            todo => self.refused(todo, kept, cx),
        }
    }

    fn deliver(
        &mut self,
        id: AgentId,
        text: String,
        images: Vec<Arc<Vec<u8>>>,
        cx: &mut Context<Self>,
        kept: Draft,
    ) {
        // sent to an idle agent: "Working" and the stop button at once (`Agents::starting`)
        self.sync_busy(cx);
        self.tick(cx);
        self.refresh();
        cx.notify();
        cx.spawn(async move |this, cx| {
            let (typed, pictures) = (text.clone(), images.clone());
            let outcome = cx
                .background_spawn(async move { remote::send(&id, &typed, &pictures) })
                .await;
            let _ = this.update(cx, |this, cx| {
                let failed = outcome.is_err() && !this.state.confirmed;
                match this.state.sent(outcome) {
                    Do::Send(id, text) => {
                        let (images, kept) = this.take_held(&text);
                        this.deliver(id, text, images, cx, kept);
                    }
                    // refused while it works: a queued bubble, sent when the turn ends
                    Do::Hold => this.outbox.insert(0, (text, images, kept)),
                    _ if failed => this.composer.update(cx, |c, cx| c.restore(kept, cx)),
                    _ => {}
                }
                this.sync_busy(cx);
                this.refresh();
                cx.notify();
            });
        })
        .detach();
    }

    /// The first held prompt goes once the agent is free to take it (after each event).
    pub(super) fn retry_held(&mut self, cx: &mut Context<Self>) {
        if let Do::Send(id, text) = self.state.retry() {
            let (images, kept) = self.take_held(&text);
            self.deliver(id, text, images, cx, kept);
        }
    }

    /// The held message with these words (its pictures and draft), taken out; the entries the
    /// state no longer holds go too.
    fn take_held(&mut self, text: &str) -> (Vec<Arc<Vec<u8>>>, Draft) {
        let held = std::mem::take(&mut self.outbox);
        let mut found = None;
        for (words, images, kept) in held {
            match () {
                _ if found.is_none() && words == text => found = Some((images, kept)),
                _ if self.state.held.contains(&words) => self.outbox.push((words, images, kept)),
                _ => {}
            }
        }
        found.unwrap_or_default()
    }
}
