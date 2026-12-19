//! The agent navigator's gpui view (Alt-'): the picker's wide sheet over the window with the
//! filter line on top, then the categories, the selected category's agents, and the selected
//! agent's card. Keys go to `nav`; Enter emits the agent to open.

use gpui::{
    Context, Div, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Window, div, prelude::*, px,
};
use valerie_proto::{Agent, AgentId, Status};

use super::item::tilde;
use super::nav::{Group, Listed, Mode, Nav, Out, category, state_word};
use super::rows::marked;
use super::sheet;
use crate::fonts;
use crate::theme::{Theme, size};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavEvent {
    Open(AgentId),
    Dismiss,
}

pub struct AgentNav {
    nav: Nav,
    focus: FocusHandle,
}

impl EventEmitter<NavEvent> for AgentNav {}

impl AgentNav {
    /// The navigator over `agents`, on the open one.
    pub fn new(
        agents: Vec<Agent>,
        open: Option<AgentId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        AgentNav {
            nav: Nav::new(agents, open),
            focus,
        }
    }

    /// The agent list changed (the shell passes every new one).
    pub fn set_agents(&mut self, agents: Vec<Agent>, cx: &mut Context<Self>) {
        self.nav.set_agents(agents);
        cx.notify();
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let m = &k.modifiers;
        if m.alt || m.control || m.platform {
            return;
        }
        cx.stop_propagation();
        let key = match (m.shift, k.key.chars().count()) {
            (true, 1) => k.key.to_uppercase(),
            _ => k.key.clone(),
        };
        match self.nav.key(&key, k.key_char.as_deref()) {
            Out::Stay => cx.notify(),
            Out::Close => cx.emit(NavEvent::Dismiss),
            Out::Open(pid) => cx.emit(NavEvent::Open(pid)),
        }
    }
}

fn dot(status: Status, t: &Theme) -> Div {
    let c = match status {
        Status::Busy => t.mark_work,
        Status::Waiting => t.mark_need,
        Status::Idle => t.mark_idle,
    };
    div().flex_none().size(px(size::DOT())).rounded_full().bg(c)
}

/// A column row: lit when selected in the focused column, softly when selected elsewhere.
fn row(on: bool, par: bool, t: &Theme) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::PICK_PAD()))
        .h(px(size::PICK_ROW()))
        .px(px(size::PICK_PAD()))
        .rounded(px(size::PICK_CHIP_RADIUS()))
        .text_color(if on || par { t.text } else { t.text_2 })
        .when(on, |d| d.bg(t.text.opacity(0.11)))
        .when(par && !on, |d| d.bg(t.text.opacity(0.06)))
}

fn column(w: f32, t: &Theme) -> Div {
    let col = div()
        .flex()
        .flex_col()
        .flex_none()
        .w(px(w))
        .gap(px(2.0))
        .p(px(5.0));
    col.h_full()
        .overflow_hidden()
        .border_r_1()
        .border_color(t.line)
}

impl AgentNav {
    fn top(&self, t: &Theme) -> Div {
        let insert = self.nav.mode == Mode::Insert;
        let caret = div()
            .w(px(size::PICK_CARET))
            .h(px(size::PICK_UI() + 3.0))
            .bg(t.text);
        let query = div().flex().items_center().gap(px(5.0)).child("›").child(
            (div()
                .flex()
                .items_center()
                .font_family(fonts::MONO)
                .text_color(t.text))
            .child(self.nav.query.clone())
            .when(insert, |d| d.child(caret)),
        );
        let hint = match insert {
            true => "INSR  Enter open · Esc normal",
            false => "NORM  hjkl · i / filter · Enter open · q close",
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(size::cp(10.0)))
            .h(px(size::PICK_HEAD()))
            .px(px(size::PICK_ROW_X()))
            .border_b_1()
            .border_color(t.line)
            .text_color(t.text_3)
            .child(div().text_color(t.text_2).child("agents"))
            .child(query)
            .child(
                div()
                    .ml_auto()
                    .font_family(fonts::MONO)
                    .text_size(px(size::CAPTION().0))
                    .child(hint),
            )
    }

    fn groups(&self, gs: &[Group], t: &Theme) -> Div {
        column(size::NAV_GROUPS_W(), t).children(gs.iter().enumerate().map(|(g, group)| {
            let par = g == self.nav.g;
            let count = div().text_size(px(size::CAPTION().0)).text_color(t.text_3);
            row(par && self.nav.col == 0, par, t)
                .child(div().flex_1().child(group.name))
                .child(count.child(group.items.len().to_string()))
        }))
    }

    fn agents(&self, items: &[Listed], t: &Theme) -> Div {
        column(size::NAV_AGENTS_W(), t).children(items.iter().enumerate().map(|(i, l)| {
            let a = &self.nav.agents[l.at];
            let name = div()
                .flex_1()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap();
            let word = div()
                .flex_none()
                .text_size(px(size::CAPTION().0))
                .text_color(t.text_3);
            row(i == self.nav.i && self.nav.col == 1, i == self.nav.i, t)
                .child(dot(a.status, t))
                .child(name.child(marked(&a.name, &l.hits, t)))
                .child(word.child(state_word(a.status)))
        }))
    }

    fn card(&self, t: &Theme) -> Option<Div> {
        let a = self.nav.selected()?;
        let head = div()
            .flex()
            .items_center()
            .gap(px(size::PICK_PAD()))
            .child(dot(a.status, t));
        let head = head
            .child(
                div()
                    .text_color(t.text)
                    .font_weight(gpui::FontWeight::MEDIUM)
                    .child(a.name.clone()),
            )
            .child(
                div()
                    .text_color(t.text_3)
                    .child(format!("· {}", category(&a.cwd))),
            );
        let line = |s: String, c| {
            div()
                .whitespace_nowrap()
                .overflow_hidden()
                .text_color(c)
                .child(s)
        };
        Some(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w_0()
                .gap(px(4.0))
                .px(px(size::cp(16.0)))
                .py(px(size::cp(12.0)))
                .child(head)
                .child(line(tilde(&a.cwd), t.text_2).font_family(fonts::MONO))
                .child(line(state_word(a.status).to_string(), t.text_2)),
        )
    }
}

impl Focusable for AgentNav {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for AgentNav {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = Theme::current(window);
        let vp = window.viewport_size();
        let (w, h) = sheet::wide(vp.width / px(1.0), vp.height / px(1.0) - size::BAR_H());
        let gs = self.nav.groups();
        let none = match self.nav.query.is_empty() {
            true => "no agents",
            false => "no agent matches",
        };
        let cols = match gs.get(self.nav.g) {
            Some(cur) => div()
                .child(self.groups(&gs, &t))
                .child(self.agents(&cur.items, &t))
                .children(self.card(&t)),
            None => div().p(px(size::cp(16.0))).text_color(t.text_3).child(none),
        };
        let body = sheet::surface(&t)
            .w(px(w))
            .h(px(h))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down_out(cx.listener(|_, _, _, cx| cx.emit(NavEvent::Dismiss)))
            .font_family(fonts::SANS)
            .text_size(px(size::PICK_UI()))
            .child(self.top(&t))
            .child(cols.flex().flex_1().min_h_0());
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
    }
}
