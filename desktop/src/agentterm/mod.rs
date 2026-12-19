//! The agent column: the conversation, or (Alt-s) the agent's own tmux pane live, as iter-864's
//! termview: keys go to Claude Code, the app's chords stay the app's, the pane is sized to the
//! column and gets its size back when the terminal goes; `/login` and `/logout` open it.

pub mod flip;

use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, Subscription, Task, Window, div,
    prelude::*, px,
};
use valerie_proto::{AgentId, PaneAt, routes};

use crate::agents::composer_view::Submit;
use crate::agents::view::AgentsView;
use crate::shell::column::{Column, Header};
use crate::term::view::{Exited, TermView};

pub struct AgentColumn {
    thread: Entity<AgentsView>,
    /// The terminal is the chosen view (one choice for every agent).
    on: bool,
    term: Option<(AgentId, Entity<TermView>)>,
    /// A swap under way: when it began and whether towards the terminal.
    flip: Option<(Instant, bool)>,
    asking: Option<(AgentId, Task<()>)>,
    _gone: Option<Subscription>,
    _follow: Subscription,
    _login: Subscription,
}

impl AgentColumn {
    pub fn new(thread: Entity<AgentsView>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let _follow = cx.observe_in(&thread, window, |this, _, window, cx| {
            // The thread repaints itself. A column notification also runs every
            // parked window's header observer. The shell catches up after the scroll.
            if !this.on && this.flip.is_none() && crate::still::hold() {
                return;
            }
            if this.on {
                this.attach(window, cx);
            }
            this.focus_drawn(window, cx);
            cx.notify();
        });
        // `/login` or `/logout` sent: the sign-in finishes in the agent's own pane (iter-864)
        let composer = thread.read(cx).composer.clone();
        let _login = cx.subscribe_in(&composer, window, |this, _, ev: &Submit, window, cx| {
            if matches!(ev.0.trim(), "/login" | "/logout") && !this.on {
                this.toggle(window, cx);
            }
        });
        AgentColumn {
            thread,
            on: false,
            term: None,
            flip: None,
            asking: None,
            _gone: None,
            _follow,
            _login,
        }
    }

    /// Alt-s: the thread ↔ the agent's terminal, with the keyboard.
    pub fn toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.on = !self.on;
        self.flip = Some((Instant::now(), self.on));
        if self.on {
            self.attach(window, cx);
        }
        window.focus(&self.focus_handle(cx), cx);
        cx.notify();
    }

    /// Asks where the open agent's pane is, once per agent, and shows it.
    fn attach(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.thread.read(cx).state().open.clone() else {
            return;
        };
        let shown = self.term.as_ref().is_some_and(|(t, _)| *t == id);
        if shown || self.asking.as_ref().is_some_and(|(a, _)| *a == id) {
            return;
        }
        let path = id.route(&routes::pane(id.pid));
        let want = id.clone();
        let task = cx.spawn_in(window, async move |this, cx| {
            let got = cx.background_spawn(async move { crate::client::get(&path) });
            let at = got
                .await
                .ok()
                .and_then(|b| serde_json::from_str::<PaneAt>(&b).ok());
            let _ = this.update_in(cx, |this, window, cx| this.show(want, at, window, cx));
        });
        self.asking = Some((id, task));
    }

    fn show(
        &mut self,
        id: AgentId,
        at: Option<PaneAt>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.asking = None;
        let still = self.thread.read(cx).state().open.as_ref() == Some(&id);
        let Some(at) = at.filter(|_| still && self.on) else {
            return cx.notify();
        };
        let term = cx.new(|cx| TermView::mirror(&at, window, cx));
        let gone = cx.subscribe_in(&term, window, |this, term, _: &Exited, window, cx| {
            if term.read(cx).focus_handle(cx).contains_focused(window, cx) {
                window.focus(&this.thread.read(cx).focus_handle(cx), cx);
            }
            this.term = None;
            cx.notify();
        });
        self._gone = Some(gone);
        let mine = self.thread.read(cx).may_take_keys(window, cx);
        self.term = Some((id, term));
        if mine {
            window.focus(&self.focus_handle(cx), cx);
        }
        cx.notify();
    }

    /// Focus never stays on a terminal that isn't drawn (another agent opened): the thread
    /// takes it, so the keys go on reaching the window.
    fn focus_drawn(&self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, term)) = &self.term else {
            return;
        };
        let drawn = self.shown_term(cx).is_some() && (self.on || self.flip.is_some());
        if !drawn && term.read(cx).focus_handle(cx).contains_focused(window, cx) {
            window.focus(&self.thread.read(cx).focus_handle(cx), cx);
        }
    }

    /// The terminal is drawn now (chosen, or in a swap) and is the open agent's.
    fn shown_term(&self, cx: &App) -> Option<Entity<TermView>> {
        let open = self.thread.read(cx).state().open.clone();
        let (id, term) = self.term.as_ref()?;
        (Some(id) == open.as_ref()).then(|| term.clone())
    }
}

impl Focusable for AgentColumn {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        match self.shown_term(cx).filter(|_| self.on) {
            Some(term) => term.read(cx).focus_handle(cx),
            None => self.thread.read(cx).focus_handle(cx),
        }
    }
}

impl Column for AgentColumn {
    fn header(&self, cx: &App) -> Header {
        let mut header = self.thread.read(cx).header(cx);
        if self.on && self.shown_term(cx).is_some() {
            header.mode = "TERM";
        }
        header
    }

    fn icon(&self, cx: &App) -> &'static str {
        match self.on && self.shown_term(cx).is_some() {
            true => "terminal",
            false => self.thread.read(cx).icon(cx),
        }
    }

    fn follows(&self, cx: &App) -> Option<u64> {
        self.thread.read(cx).follows(cx)
    }
}

impl Render for AgentColumn {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let flip = self
            .flip
            .filter(|(at, _)| at.elapsed() < crate::motion::scaled(flip::FLIP));
        self.flip = flip;
        if flip.is_none() && !self.on {
            // Back on the thread: the pane is let go (and its size put back).
            self.term = None;
        }
        // Kept as last drawn on a frame the shell heard of no change for: a mark ticking in the
        // thread then redraws the mark, the column and the thread replayed around it.
        let full = gpui::StyleRefinement::default().size_full();
        let thread: AnyElement = crate::still::view(self.thread.clone(), full).into_any_element();
        let Some(term) = self.shown_term(cx) else {
            return div().size_full().child(thread);
        };
        let Some((at, to)) = flip else {
            let shown = if self.on {
                term.into_any_element()
            } else {
                thread
            };
            return div().size_full().child(shown);
        };
        crate::asks::frame(window, "agentcolumn:flip");
        let t = at.elapsed().as_secs_f32() / crate::motion::scaled(flip::FLIP).as_secs_f32();
        let (ta, ty, ma, my) = flip::looks(t, to);
        let layer = |id: &'static str, el: AnyElement, a: f32, y: f32| {
            div()
                .id(id)
                .absolute()
                .size_full()
                .top(px(y))
                .opacity(a)
                .child(el)
        };
        div()
            .relative()
            .size_full()
            .child(layer("agent-thread", thread, ta, ty))
            .child(layer("agent-term", term.into_any_element(), ma, my))
    }
}
