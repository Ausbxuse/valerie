//! The todo column's gpui view: follows Home.md on the server, takes iter-864's keys (`j` `k`
//! `x` `o` `i` `dd` `u`, `H` history; none shown on screen) and makes the changes they ask for.

use std::{cell::Cell, rc::Rc};

use gpui::{
    Bounds, Context, FocusHandle, Focusable, KeyDownEvent, Pixels, ScrollHandle, Task, Window, div,
    prelude::*,
};
use valerie_proto::vault::{Restore, TodoOp, Version};
use valerie_proto::{Event, routes};

use super::state::{Do, Todos};
use crate::agents::composer::{Action, Key};
use crate::client;

pub struct TodoView {
    pub(super) state: Todos,
    pub(super) focus: FocusHandle,
    pub(super) scroll: ScrollHandle,
    /// The caret's bounds as last painted: where the input method puts its candidates.
    pub(super) caret: Rc<Cell<Option<Bounds<Pixels>>>>,
    _stream: Task<()>,
}

impl TodoView {
    pub fn new(_: &mut Window, cx: &mut Context<Self>) -> Self {
        TodoView {
            state: Todos::default(),
            focus: cx.focus_handle(),
            scroll: ScrollHandle::new(),
            caret: Rc::default(),
            _stream: follow(cx),
        }
    }

    /// The header's mode word: `INSR` while a line is typed.
    pub fn mode(&self) -> &'static str {
        if self.state.edit.is_some() {
            "INSR"
        } else {
            "TODO"
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let m = &ks.modifiers;
        if m.alt || m.platform {
            return; // the app's chords
        }
        if self.state.edit.is_some() {
            self.edit_key(ks.key.as_str(), m.control, cx);
            return;
        }
        if m.control || ks.key.starts_with('f') && ks.key.len() > 1 {
            return;
        }
        cx.stop_propagation();
        let todo = self.state.key(ks.key.as_str(), m.shift);
        self.run(todo, cx);
        self.reveal();
        cx.notify();
    }

    /// Editing keys; printable ones fall through to the input handler (input.rs).
    fn edit_key(&mut self, key: &str, control: bool, cx: &mut Context<Self>) {
        let clip;
        let key = match (control, key) {
            (false, "enter") | (true, "[") => return self.save(cx),
            (true, "c") => {
                self.state.cancel();
                cx.stop_propagation();
                return cx.notify();
            }
            (false, "backspace") | (true, "h") => Key::Backspace,
            (false, "delete") => Key::Delete,
            (false, "left") => Key::Left,
            (false, "right") => Key::Right,
            (false, "home") | (true, "a") => Key::Home,
            (false, "end") | (true, "e") => Key::End,
            (false, "escape") => Key::Escape,
            (true, "w") => Key::DeleteWord,
            (true, "u") => Key::DeleteLine,
            (true, "v") => {
                clip = cx.read_from_clipboard().and_then(|c| c.text());
                Key::Paste(clip.as_deref().unwrap_or(""))
            }
            _ => return,
        };
        cx.stop_propagation();
        let Some(edit) = self.state.edit.as_mut() else {
            return;
        };
        if edit.draft.key(key) == Action::Leave {
            return self.save(cx);
        }
        cx.notify();
    }

    fn save(&mut self, cx: &mut Context<Self>) {
        let todo = self.state.save();
        self.run(todo, cx);
        cx.notify();
    }

    /// Keeps the selected line in view.
    fn reveal(&self) {
        let lines = &self.state.lines;
        let drawn = |i: usize| {
            (0..i)
                .filter(|&j| super::state::is_drawn(&lines[j]))
                .count()
        };
        let at = match &self.state.history {
            Some(h) => h.sel,
            None => self.state.selected().map_or(0, drawn),
        };
        self.scroll.scroll_to_item(at);
    }

    /// Makes the request off the main thread; its answer comes back into the state.
    pub(super) fn run(&mut self, todo: Do, cx: &mut Context<Self>) {
        match todo {
            Do::None => {}
            Do::Send { op, undoable } => {
                let body = serde_json::to_value(&op).expect("ops serialize");
                self.call(
                    cx,
                    move || client::post(routes::TODO_OP, body),
                    move |v, text| {
                        let undo: TodoOp =
                            serde_json::from_str(&text).map_err(|e| e.to_string())?;
                        v.state.sent(undo, undoable);
                        Ok(())
                    },
                );
            }
            Do::History => self.call(
                cx,
                || client::get(routes::TODO_HISTORY),
                |v, text| {
                    let list: Vec<Version> =
                        serde_json::from_str(&text).map_err(|e| e.to_string())?;
                    v.state.versions(list);
                    Ok(())
                },
            ),
            Do::Restore(name) => {
                let body = serde_json::to_value(Restore { name }).expect("restores serialize");
                self.call(
                    cx,
                    move || client::post(routes::TODO_RESTORE, body),
                    |_, _| Ok(()),
                );
            }
        }
    }

    fn call(
        &mut self,
        cx: &mut Context<Self>,
        job: impl FnOnce() -> Result<String, String> + Send + 'static,
        then: impl FnOnce(&mut Self, String) -> Result<(), String> + 'static,
    ) {
        cx.spawn(async move |this, cx| {
            let answer = cx.background_spawn(async move { job() }).await;
            let _ = this.update(cx, |v, cx| {
                if let Err(e) = answer.and_then(|text| then(v, text)) {
                    v.state.error = Some(e);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

/// Follows `GET /todos` until the view is gone.
fn follow(cx: &mut Context<TodoView>) -> Task<()> {
    client::stream(routes::TODOS.into(), cx, |v, event, cx| {
        if let Event::Todos(lines) = event {
            v.state.apply(lines);
            cx.notify();
        }
    })
}

impl Focusable for TodoView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for TodoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focused = self.focus.is_focused(window);
        div()
            .id("todo")
            .key_context("Todo")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .size_full()
            .child(self.body(focused, window, cx))
    }
}
