//! The inbox's gpui view (Alt-o with two or more agents waiting): follows the agent list and the
//! conversation of each waiting agent, answers in place, and tells the shell where to go.

use std::collections::HashMap;

use gpui::{
    Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, ScrollHandle, Task, Window, div,
    prelude::*,
};
use valerie_proto::{Agent, AgentId, Answer, Event, routes};

use super::ahead::ASKS;
use super::state::{Do, Inbox};
use crate::client;
use crate::warm::Hold;

pub enum InboxEvent {
    /// Enter: open this agent.
    Go(AgentId),
    /// Esc or q.
    Close,
}

pub struct InboxView {
    pub(super) state: Inbox,
    pub(super) hold: Hold,
    /// Why the last answer didn't go through.
    pub(super) note: Option<String>,
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    /// One stream per followed agent; dropping it stops following.
    streams: HashMap<AgentId, Task<()>>,
    _agents: Task<()>,
}

impl EventEmitter<InboxEvent> for InboxView {}

impl InboxView {
    /// Over `agents` as the window lists them now; shown once each question is in.
    pub fn new(agents: &[Agent], window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let mut state = Inbox::default();
        state.agents(agents);
        for id in state.followed() {
            let known = ASKS.get(&id);
            state.remember(&id, known);
        }
        let mut view = InboxView {
            hold: Hold::new(cx),
            state,
            note: None,
            focus,
            scroll: ScrollHandle::new(),
            streams: HashMap::new(),
            _agents: follow(routes::AGENTS.into(), cx, |v, event, cx| {
                if let Event::Agents(list) = event {
                    v.state.agents(&list);
                    v.sync(cx);
                }
            }),
        };
        view.sync(cx);
        view
    }

    /// Follows the conversations of the agents that wait, and only those.
    fn sync(&mut self, cx: &mut Context<Self>) {
        let wanted = self.state.followed();
        self.streams.retain(|id, _| wanted.contains(id));
        for id in wanted {
            let path = id.route(&routes::stream(id.pid));
            self.streams.entry(id.clone()).or_insert_with(|| {
                follow(path, cx, move |v, event, _| match event {
                    Event::Reset(messages) => v.state.said(&id, &messages),
                    Event::Message(m) => v.state.said(&id, &[m]),
                    Event::Ask(ask) => {
                        if let Some(ask) = &ask {
                            ASKS.put(id.clone(), ask.clone());
                        }
                        v.state.ask(&id, ask)
                    }
                    _ => {}
                })
            });
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = &ks.modifiers;
        if m.alt || m.platform || m.control {
            return; // the app's chords
        }
        cx.stop_propagation();
        let todo = self.state.key(ks.key.as_str());
        self.run(todo, cx);
        self.scroll.scroll_to_item(self.state.sel);
        cx.notify();
    }

    /// A clicked choice of `id`'s question.
    pub(super) fn clicked(&mut self, id: &AgentId, key: &str, cx: &mut Context<Self>) {
        self.state.select(id);
        let todo = self.state.choose(key);
        self.run(todo, cx);
        cx.notify();
    }

    fn run(&mut self, todo: Do, cx: &mut Context<Self>) {
        match todo {
            Do::None => {}
            Do::Close => cx.emit(InboxEvent::Close),
            Do::Go(id) => cx.emit(InboxEvent::Go(id)),
            Do::Answer(id, key) => {
                self.note = None;
                let body = serde_json::to_value(Answer {
                    key,
                    text: String::new(),
                })
                .expect("answers serialize");
                let path = id.route(&routes::answer(id.pid));
                cx.spawn(async move |this, cx| {
                    let sent = cx.background_spawn(async move { client::post(&path, body) });
                    if let Err(why) = sent.await {
                        let _ = this.update(cx, |v, cx| {
                            v.state.failed(&id);
                            v.note = Some(format!("not answered: {why}"));
                            cx.notify();
                        });
                    }
                })
                .detach();
            }
        }
    }
}

/// Follows the event stream at `path`, handing each event to `on` and redrawing.
fn follow(
    path: String,
    cx: &mut Context<InboxView>,
    on: impl Fn(&mut InboxView, Event, &mut Context<InboxView>) + 'static,
) -> Task<()> {
    client::stream(path, cx, move |v, event, cx| {
        on(v, event, cx);
        cx.notify();
    })
}

impl Focusable for InboxView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for InboxView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("inbox")
            .key_context("Inbox")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .child(self.sheet(window, cx))
    }
}
