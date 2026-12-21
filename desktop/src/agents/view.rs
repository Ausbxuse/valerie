//! The agent column's contents: the open agent's conversation with the composer over its foot
//! (the shell draws the sheet, its header and the rail). Carries out what `state::Agents`
//! decides: streams and sends.

use std::collections::HashSet;
use std::sync::Arc;

use gpui::{Context, Entity, FocusHandle, ListState, Subscription, Task, Window, prelude::*};
use valerie_proto::{Agent, AgentId, Event, routes};

use super::attachments::model::Draft;
use super::composer_view::{ComposerView, Leave, Stop, Submit};
use super::copy::Copied;
use super::keys::Keys;
use super::scroll::Follow;
use super::state::{Agents, Do};
use super::steps::Row;
use super::tray::{Tray, model_words};
use crate::client;
use crate::theme::size;

pub struct AgentsView {
    pub(super) state: Agents,
    /// An agent asked for by name at start, opened once it is listed.
    wanted: Option<String>,
    /// Give the pane the keyboard at the next frame (an agent just opened).
    focus_pane: bool,
    /// The composer had the keys last (insert mode), not the thread: the pane's, as iter-864's
    /// `insert`, so it carries over to the next agent and a column focus lands there.
    pub(super) insert: bool,
    pub(super) rows: Vec<Row>,
    /// Keys of the steps and groups shown open.
    pub(super) opened: HashSet<String>,
    pub(super) reveal: super::reveal::Reveal,
    pub(super) list: ListState,
    /// A key scroll's glide (scroll_view.rs).
    pub(super) glide: super::glide::Glide,
    pub composer: Entity<ComposerView>,
    /// The composer's height as last laid out: the thread keeps that much room under its end.
    pub(super) composer_h: std::rc::Rc<std::cell::Cell<f32>>,
    /// The conversation's own keys (view_keys.rs), while the composer doesn't have them.
    pub(super) keys: Keys,
    pub(super) thread_focus: FocusHandle,
    pub(super) follow: Follow,
    pub(super) place: super::place::Place,
    pub(super) copied: Copied,
    /// The step line under the pointer (`za` opens it).
    pub(super) hovered: Option<String>,
    pub(super) select: super::select_view::Select,
    /// Device px per logical px, as last drawn.
    pub(super) scale: f32,
    /// The route of the sent picture open over the window.
    pub(super) lightbox: Option<String>,
    /// Wakes the live line while a turn runs.
    pub(super) tick: Option<Task<()>>,
    _composer: [Subscription; 4],
    /// The open shell steps' output files, followed.
    pub(super) outputs: super::shell_out::Outputs,
    /// The open agent's conversation stream; dropping it stops following.
    following: Option<Task<()>>,
    pub(super) listed: super::steady_view::Listed,
    pub(super) rail: super::rail::Rail,
    pub(super) density: super::density::Density,
    /// Held messages' pictures and drafts (outbox.rs).
    pub(super) outbox: Vec<super::outbox::Held>,
    _submit: Subscription,
}

impl AgentsView {
    pub fn new(wanted: Option<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let composer = cx.new(|cx| ComposerView::new(window, cx));
        let submit = cx.subscribe(&composer, |this, _, Submit(text, images, kept), cx| {
            this.submit(text.clone(), images.clone(), kept.clone(), cx)
        });
        let thread_focus = cx.focus_handle();
        let thread = thread_focus.clone();
        composer.update(cx, |c, cx| c.set_thread(thread, window, cx));
        let leave = cx.subscribe_in(&composer, window, |this, _, _: &Leave, window, cx| {
            window.focus(&this.thread_focus, cx)
        });
        let stop = cx.subscribe(&composer, |this, _, _: &Stop, cx| {
            this.request(this.state.interrupt(), cx)
        });
        let to_insert = composer.read(cx).focus_handle();
        let insert = cx.on_focus(&to_insert, window, |this, _, cx| this.set_insert(true, cx));
        let normal = cx.on_focus(&thread_focus, window, |this, _, cx| {
            this.set_insert(false, cx)
        });
        let list = Self::thread_list(cx);
        cx.observe_self(|_, _| crate::still::touched()).detach();
        AgentsView {
            state: Agents::default(),
            wanted,
            focus_pane: false,
            insert: false,
            rows: Vec::new(),
            opened: HashSet::new(),
            reveal: Default::default(),
            glide: Default::default(),
            list,
            composer,
            composer_h: std::rc::Rc::new(std::cell::Cell::new(
                size::COMPOSER_TOP() + size::COMPOSER_H() + size::COMPOSER_GAP_BELOW(),
            )),
            keys: Keys::default(),
            thread_focus,
            follow: Follow::default(),
            place: Default::default(),
            copied: Copied::default(),
            hovered: None,
            select: Default::default(),
            scale: 1.0,
            lightbox: None,
            tick: None,
            _composer: [leave, stop, insert, normal],
            outputs: Default::default(),
            following: None,
            listed: super::steady_view::Listed::start(cx),
            rail: Default::default(),
            density: Default::default(),
            outbox: Vec::new(),
            _submit: submit,
        }
    }

    pub(super) fn apply(&mut self, event: Event, cx: &mut Context<Self>) {
        let agents = matches!(event, Event::Agents(_));
        // On startup the restored window can open before the list tells us its project.
        let unlisted = agents && self.state.awaiting && self.state.preview_agent().is_none();
        let working = matches!(event, Event::Working(_) | Event::Ask(_));
        let save = matches!(event, Event::Reset(_) | Event::Working(None));
        let held = self.state.held.len();
        self.state.apply(event);
        // A late receipt drops the corresponding retry draft, even for identical captions.
        if self.state.held.len() < held {
            self.outbox
                .drain(..(held - self.state.held.len()).min(self.outbox.len()));
        }
        if save {
            super::left::save(&self.state);
        }
        self.sync_busy(cx);
        if agents || working {
            self.tick(cx);
            self.retry_held(cx);
        }
        if agents {
            let wanted = self.wanted.as_ref().and_then(|name| {
                self.state
                    .list
                    .iter()
                    .find(|a| &a.name == name)
                    .map(Agent::id)
            });
            let wanted = wanted.or_else(|| self.state.returned());
            if let Some(id) = wanted {
                self.wanted = None;
                self.follow(id, cx);
            }
            if unlisted && let Some(id) = &self.state.open {
                self.recall(id, cx);
            }
            self.target(cx);
            if self.state.open.is_none() {
                self.following = None;
            }
        }
        self.sync_tray(cx);
        self.refresh();
        self.sync_outputs(cx);
        cx.notify();
    }

    /// The composer's tray (the plan, the changed files, what is queued) and model, from the
    /// conversation shown.
    fn sync_tray(&mut self, cx: &mut Context<Self>) {
        let s = &self.state;
        let cwd = s.agent().map(|a| a.cwd.clone()).unwrap_or_default();
        let tray = Tray::of(&s.messages, &s.queued, s.working.is_some(), &cwd);
        let model = model_words(&s.messages);
        self.composer
            .update(cx, |c, cx| c.set_tray(tray, model, cx));
    }

    /// What the column shows: the agent list, the open agent and its conversation.
    /// The composer has the keyboard and text in it (a live update waits for it).
    pub fn drafting(&self, window: &Window, cx: &gpui::App) -> bool {
        let c = self.composer.read(cx);
        c.focus_handle().is_focused(window) && !c.composer.is_empty()
    }

    pub fn state(&self) -> &Agents {
        &self.state
    }

    /// Opens the agent's conversation (a rail tile, `Alt-j`).
    pub fn follow(&mut self, id: AgentId, cx: &mut Context<Self>) {
        self.follow_saved(id, None, cx);
    }

    /// A saved window already knows the identity needed for the disk preview.
    pub fn follow_saved(&mut self, id: AgentId, saved: Option<Agent>, cx: &mut Context<Self>) {
        self.focus_pane = true;
        self.keep_place(&id);
        if self.state.open.as_ref() != Some(&id) {
            super::left::save(&self.state);
        }
        if let Do::Follow(id) = self.state.select(id) {
            if let Some(agent) = saved {
                self.state.restore(agent);
            }
            self.recall(&id, cx);
            self.left_agent();
            self.outputs.clear();
            self.jump_bottom();
            self.following =
                self.state.open.as_ref().map(|open| {
                    client::stream(open.route(&routes::stream(open.pid)), cx, Self::apply)
                });
            self.target(cx);
            self.sync_tray(cx);
            self.refresh();
            self.sync_busy(cx);
            cx.notify();
        }
    }

    fn recall(&self, id: &AgentId, cx: &mut Context<Self>) {
        if self.state.seen.contains_key(id) {
            return;
        }
        let Some(path) = self.state.preview_agent().map(super::left::file) else {
            return;
        };
        let id = id.clone();
        let load = cx.background_spawn(async move { (super::left::load(&path), path) });
        cx.spawn(async move |this, cx| {
            let (Some(messages), path) = load.await else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                if this
                    .state
                    .preview_agent()
                    .is_some_and(|a| super::left::file(a) == path)
                    && this.state.recall(&id, messages)
                {
                    this.sync_tray(cx);
                    this.refresh();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn submit(
        &mut self,
        text: String,
        images: Vec<Arc<Vec<u8>>>,
        kept: Draft,
        cx: &mut Context<Self>,
    ) {
        if let Some(editing) = self.composer.update(cx, |c, _| c.editing.take()) {
            return self.send_edit(editing, text, cx);
        }
        let todo = self.state.submit(text.clone());
        self.dispatch(todo, text, images, kept, cx);
    }

    /// Tells the composer whom it writes to.
    fn target(&mut self, cx: &mut Context<Self>) {
        let name = self.state.preview_agent().map(|a| a.name.clone());
        let cwd = self.state.agent().map(|a| a.cwd.clone());
        let open = self.state.open.clone();
        let others: Vec<_> = self
            .state
            .list
            .iter()
            .filter(|a| Some(a.id()) != open)
            .cloned()
            .collect();
        self.composer
            .update(cx, |c, cx| c.set_world(cwd, &others, cx));
        self.composer.update(cx, |c, cx| c.set_target(name, cx));
        self.composer.update(cx, |c, _| c.set_model_agent(open));
    }
}

#[path = "view_draw.rs"]
mod draw;
