//! A past session read-only in a column: its whole transcript from its host (`GET
//! /past/{session}?whole=true`) drawn with the thread's rows, opened at the hit's message; j/k
//! scroll, a click opens a step, q/Esc close. Nothing here sends or resumes.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, ListAlignment,
    ListOffset, ListState, Window, div, list, prelude::*, px,
};
use valerie_proto::past::{Past, Preview};
use valerie_proto::routes;

use super::at::row_of;
use crate::agents::copy::Copied;
use crate::agents::keys::LINE_PX;
use crate::agents::prose_text::Sel;
use crate::agents::rows::{self, Ctx, OnKey};
use crate::agents::steps::{self, Row};
use crate::agents::thread::column;
use crate::client;
use crate::files::view::Closed;
use crate::fonts::SANS;
use crate::keys::local::{Key, find, k};
use crate::shell::column::{Column, Header, State, Tint};
use crate::theme::Theme;
use crate::theme::size;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    Scroll(f32),
    Close,
}

/// The reading view's keys.
pub const KEYS: &[Key<Act>] = &[
    k(&["j", "down"], Act::Scroll(LINE_PX), "Scroll down a line"),
    k(&["k", "up"], Act::Scroll(-LINE_PX), "Scroll up a line"),
    k(&["ctrl+d"], Act::Scroll(LINE_PX * 12.0), "Half a page down"),
    k(&["ctrl+u"], Act::Scroll(-LINE_PX * 12.0), "Half a page up"),
    k(&["q", "escape"], Act::Close, "Close"),
];

pub struct PastView {
    past: Past,
    rows: Vec<Row>,
    /// Why it couldn't be read, else empty.
    note: String,
    list: ListState,
    opened: HashSet<String>,
    copied: Copied,
    focus: FocusHandle,
}

impl EventEmitter<Closed> for PastView {}

/// `p`'s every message, from the machine it ran on; blocks.
fn whole(p: &Past) -> Result<Preview, String> {
    let one = routes::PAST_ONE.replace("{session}", &p.session);
    let path = routes::on(&p.host, &format!("{one}?whole=true"));
    serde_json::from_str(&client::get(&path)?).map_err(|e| e.to_string())
}

impl PastView {
    pub fn new(past: Past, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let p = past.clone();
        let job = cx.background_spawn(async move { whole(&p) });
        cx.spawn(async move |this, cx| {
            let read = job.await;
            let _ = this.update(cx, |v, cx| v.read(read, cx));
        })
        .detach();
        PastView {
            past,
            rows: Vec::new(),
            note: "reading…".into(),
            list: ListState::new(0, ListAlignment::Top, px(1000.)),
            opened: HashSet::new(),
            copied: Copied::default(),
            focus,
        }
    }

    fn read(&mut self, read: Result<Preview, String>, cx: &mut Context<Self>) {
        match read {
            Ok(p) => {
                self.rows = steps::rows(&p.messages);
                self.note.clear();
            }
            Err(why) => self.note = why,
        }
        self.list.reset(self.rows.len());
        let at = row_of(&self.rows, &self.past.hit);
        self.list.scroll_to(ListOffset {
            item_ix: at,
            offset_in_item: px(0.),
        });
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let ks = &ev.keystroke;
        let key = match ks.modifiers.control {
            true => format!("ctrl+{}", ks.key),
            false => ks.key.clone(),
        };
        match find(KEYS, &key) {
            Some(Act::Scroll(by)) => self.list.scroll_by(px(by)),
            Some(Act::Close) => cx.emit(Closed),
            None => return,
        }
        cx.stop_propagation();
        cx.notify();
    }

    fn toggle(&mut self, key: &str, cx: &mut Context<Self>) {
        if !self.opened.remove(key) {
            self.opened.insert(key.to_owned());
        }
        let n = self.rows.len();
        self.list.splice(0..n, n);
        cx.notify();
    }

    fn row(&self, ix: usize, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let Some(row) = self.rows.get(ix) else {
            return div().into_any_element();
        };
        let this = cx.entity().downgrade();
        let on_toggle: OnKey = Rc::new(move |key: &str, _: &mut Window, cx: &mut App| {
            let _ = this.update(cx, |v, cx| v.toggle(key, cx));
        });
        let none: OnKey = Rc::new(|_: &str, _: &mut Window, _: &mut App| {});
        let ctx = Ctx {
            open: &self.opened,
            reveal: None,
            theme,
            copied: &self.copied,
            agent: None,
            cwd: None,
            scale: 1.0,
            on_picture: none.clone(),
            ask_at: 0,
            busy: false,
            on_toggle,
            on_answer: none,
            on_hover: Rc::new(|_: &str, _: bool, _: &mut Window, _: &mut App| {}),
            on_edit: None,
            on_redo: None,
        };
        let prev = ix.checked_sub(1).and_then(|i| self.rows.get(i));
        let sel = Sel {
            row: ix,
            ..Sel::default()
        };
        column(rows::render(row, prev, &ctx, &sel)).into_any_element()
    }
}

impl Focusable for PastView {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Column for PastView {
    fn header(&self, _: &App) -> Header {
        let title = match self.past.title.is_empty() {
            true => self.past.prompt.clone(),
            false => self.past.title.clone(),
        };
        let text = match self.note.is_empty() {
            true => "read-only".into(),
            false => self.note.clone(),
        };
        Header {
            caps: Vec::new(),
            mode: "READ",
            place: format!("{title} · {}", self.past.host),
            state: Some(State {
                text,
                tint: Tint::Plain,
            }),
            ..Header::default()
        }
    }
}

impl Render for PastView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let view = cx.entity();
        let t = theme.clone();
        let thread = list(self.list.clone(), move |ix, _, cx| {
            view.update(cx, |this, cx| this.row(ix, &t, cx))
        })
        .size_full()
        .pt(px(size::THREAD_TOP()));
        div()
            .size_full()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .text_color(theme.text)
            .font_family(SANS)
            .child(thread)
    }
}
