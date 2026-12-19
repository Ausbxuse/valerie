//! The new-task sheet's gpui view (Alt-i): loads the server's projects, takes the form's keys,
//! starts the task on the server and tells the shell which agent it became.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels, Window, div,
    prelude::*,
};
use valerie_proto::launch::{Launched, Projects};
use valerie_proto::{AgentId, routes};

use super::form::{Form, Out};
use crate::client;
use crate::warm::{self, Hold, Kept};

/// The server's projects as last read: what the sheet opens with.
static PROJECTS: Kept<(), Projects> = Kept::empty();

fn read() -> Result<Projects, String> {
    let text = client::get(routes::PROJECTS)?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Reads the projects ahead of the first Alt-i (blocks).
pub fn warm() {
    if let Ok(p) = read() {
        PROJECTS.put((), p);
    }
}

pub enum NewTaskEvent {
    /// The task started and the server lists its agent: open it.
    Launched(AgentId),
    /// Esc or Ctrl-c.
    Close,
}

pub struct NewTaskView {
    pub(super) form: Form,
    /// The server's projects are in the form (or it said why not).
    pub(super) listed: bool,
    pub(super) hold: Hold,
    /// The server's host, where the task runs.
    pub(super) host: String,
    /// A word under the form: what happened, and whether it went wrong.
    pub(super) note: Option<(String, bool)>,
    pub(super) launching: bool,
    /// What to tell the shell once an answer is in.
    pending: Option<NewTaskEvent>,
    pub(super) focus: FocusHandle,
    /// The caret's bounds as last painted: where the input method puts its candidates.
    pub(super) caret: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl EventEmitter<NewTaskEvent> for NewTaskView {}

impl NewTaskView {
    /// `projects`: the folders to offer first (the open agent's), then the server's.
    pub fn new(projects: Vec<String>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let had = warm::open(
            &PROJECTS,
            (),
            read,
            cx,
            |v: &mut Self, fresh, _| match fresh {
                Ok(p) => v.came(p),
                // the projects at hand stay; a launch says for itself that the server is away
                Err(_) if v.listed => {}
                Err(why) => (v.listed, v.note) = (true, Some((why, true))),
            },
        );
        let mut view = NewTaskView {
            form: Form::new(projects),
            listed: false,
            hold: Hold::new(cx),
            host: String::new(),
            note: None,
            launching: false,
            pending: None,
            focus,
            caret: Rc::default(),
        };
        if let Some(p) = had {
            view.came(p);
        }
        view
    }

    fn came(&mut self, p: Projects) {
        self.host = p.host;
        self.form.add(p.dirs);
        self.listed = true;
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = &ks.modifiers;
        if m.alt || m.platform {
            return; // the app's chords
        }
        let out = match (m.control, ks.key.as_str()) {
            (true, "v") => {
                let clip = cx.read_from_clipboard().and_then(|c| c.text());
                self.form.type_text(clip.as_deref().unwrap_or(""));
                Out::Changed
            }
            (ctrl, key) => self.form.key(key, ctrl, m.shift),
        };
        if out == Out::Ignored {
            return; // printable: the input handler's (input.rs)
        }
        cx.stop_propagation();
        match out {
            Out::Close => cx.emit(NewTaskEvent::Close),
            Out::Launch => self.launch(cx),
            _ => self.note = None,
        }
        cx.notify();
    }

    fn launch(&mut self, cx: &mut Context<Self>) {
        let Some(task) = self.form.task().filter(|_| !self.launching) else {
            return;
        };
        self.launching = true;
        let body = serde_json::to_value(&task).expect("tasks serialize");
        self.call(
            cx,
            move || client::post(routes::LAUNCH, body),
            |v, text| {
                v.launching = false;
                let l: Launched = serde_json::from_str(&text).map_err(|e| e.to_string())?;
                v.started(l);
                Ok(())
            },
        );
    }

    fn started(&mut self, l: Launched) {
        let event = match l.pid {
            Some(pid) => NewTaskEvent::Launched(AgentId {
                host: self.host.clone(),
                pid,
            }),
            None => {
                self.form.started();
                let what = format!("started in tmux window {}; it isn't listed yet", l.window);
                self.note = Some((what, false));
                return;
            }
        };
        self.pending = Some(event);
    }

    /// Runs `job` off the main thread and hands its answer to `then`; an error becomes the note.
    fn call(
        &self,
        cx: &mut Context<Self>,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
        then: impl FnOnce(&mut Self, String) -> Result<(), String> + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { job() }).await;
            let _ = this.update(cx, |v, cx| {
                if let Err(e) = answer.and_then(|text| then(v, text)) {
                    v.launching = false;
                    v.note = Some((e, true));
                }
                if let Some(event) = v.pending.take() {
                    cx.emit(event);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

impl Focusable for NewTaskView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for NewTaskView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        div()
            .id("newtask")
            .key_context("NewTask")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .child(self.sheet(focused, window, cx))
    }
}
