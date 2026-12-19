//! Answering the agent's question and stopping its turn, off the main thread: the answer's
//! reply (the question on screen after it) replaces the card, or clears it.

use gpui::{AppContext as _, Context};
use valerie_proto::{AgentId, Answer, Ask, Event, routes};

use super::attachments::model::Draft;
use super::state::Do;
use super::view::AgentsView;
use crate::client;

impl AgentsView {
    /// A refused send keeps its words in the composer and says why; anything else is a request.
    pub(super) fn refused(&mut self, todo: Do, kept: Draft, cx: &mut Context<Self>) {
        let Do::Refuse(why) = todo else {
            return self.request(todo, cx);
        };
        self.composer.update(cx, |c, cx| c.restore(kept, cx));
        self.say(why);
        cx.notify();
    }

    /// Stops the turn or answers the question, off the main thread; the stream shows the result.
    pub(super) fn request(&mut self, todo: Do, cx: &mut Context<Self>) {
        let answer = matches!(todo, Do::Answer(..) | Do::Write(..));
        let (path, body) = match todo {
            Do::Interrupt(id) => (
                id.route(&routes::interrupt(id.pid)),
                serde_json::Value::Null,
            ),
            Do::Type(key) => {
                self.state.typing = Some(key);
                self.refresh();
                return cx.notify();
            }
            Do::Answer(id, key) => answer_post(&id, key, String::new()),
            Do::Write(id, key, text) => answer_post(&id, key, text),
            _ => return,
        };
        cx.spawn(async move |this, cx| {
            let sent = cx
                .background_spawn(async move {
                    let sent = client::post(&path, body);
                    if let Err(why) = &sent {
                        eprintln!("valerie: {path}: {why}");
                    }
                    sent.ok()
                })
                .await;
            let Some(after) = sent.filter(|_| answer) else {
                return;
            };
            // the question on screen after the answer: a ticked box, or the next of several
            let after = serde_json::from_str::<Option<Ask>>(&after).ok().flatten();
            let _ = this.update(cx, |this, cx| {
                match after {
                    Some(ask) => this.state.apply(Event::Ask(Some(ask))),
                    None => this.state.answered(),
                }
                this.refresh();
                this.sync_busy(cx);
                cx.notify();
            });
        })
        .detach();
    }
}

/// The answer route and body for `key`, with `text` for a free-text choice.
fn answer_post(id: &AgentId, key: String, text: String) -> (String, serde_json::Value) {
    let body = serde_json::to_value(Answer { key, text }).unwrap_or_default();
    (id.route(&routes::answer(id.pid)), body)
}
