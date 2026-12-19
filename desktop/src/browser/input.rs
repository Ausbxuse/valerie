//! The page's input: mouse buttons, moves and the wheel go to the host in the page's CSS px;
//! a click ends link hints and closes the address field.

use browser_wire::{Button, Cmd, mods};
use gpui::{
    Context, Div, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels,
    Point, ScrollDelta, ScrollWheelEvent, Stateful, Window, prelude::*,
};

use super::view::BrowserView;

/// A wheel "line" in CSS px.
const LINE_PX: f32 = 40.0;

pub(super) fn wire_mods(m: &Modifiers) -> u32 {
    [
        (m.shift, mods::SHIFT),
        (m.control, mods::CONTROL),
        (m.alt, mods::ALT),
    ]
    .into_iter()
    .filter(|(on, _)| *on)
    .fold(0, |acc, (_, bit)| acc | bit)
}

fn button(b: MouseButton) -> Option<Button> {
    match b {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Right),
        _ => None,
    }
}

impl BrowserView {
    /// `at` (window px) in the page's CSS px.
    fn css(&self, at: Point<Pixels>) -> (i32, i32) {
        let o = self.bounds.get().origin;
        let k = |v: Pixels| (f32::from(v) / self.zoom).round() as i32;
        (k(at.x - o.x), k(at.y - o.y))
    }

    pub(super) fn send(&self, cmd: Cmd) {
        if let Some(host) = &self.host {
            host.send(cmd);
        }
    }

    fn click(&mut self, at: Point<Pixels>, b: MouseButton, up: bool, clicks: usize, m: &Modifiers) {
        let (x, y) = self.css(at);
        let (button, clicks) = (button(b), clicks as i32);
        self.send(Cmd::Mouse {
            id: self.tab.id,
            x,
            y,
            button,
            up,
            clicks,
            mods: wire_mods(m),
        });
    }

    pub(super) fn on_mouse(page: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        let mut page = page
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_scroll_wheel(cx.listener(Self::wheel));
        for b in [MouseButton::Left, MouseButton::Middle, MouseButton::Right] {
            page = page
                .on_mouse_down(b, cx.listener(Self::mouse_down))
                .on_mouse_up(b, cx.listener(Self::mouse_up));
        }
        page
    }

    pub(super) fn mouse_down(
        &mut self,
        e: &MouseDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) {
        w.focus(&self.focus, cx);
        self.ctrl_click = e.modifiers.control;
        self.field = None;
        self.end_hints();
        self.click(e.position, e.button, false, e.click_count, &e.modifiers);
        cx.notify();
    }

    pub(super) fn mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, _: &mut Context<Self>) {
        self.click(e.position, e.button, true, e.click_count, &e.modifiers);
    }

    pub(super) fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, _: &mut Context<Self>) {
        let (x, y) = self.css(e.position);
        let m = wire_mods(&e.modifiers);
        let held = e.pressed_button.and_then(button).map_or(0, |b| match b {
            Button::Left => mods::LEFT_BUTTON,
            Button::Middle => mods::MIDDLE_BUTTON,
            Button::Right => mods::RIGHT_BUTTON,
        });
        self.send(Cmd::Mouse {
            id: self.tab.id,
            x,
            y,
            button: None,
            up: false,
            clicks: 0,
            mods: m | held,
        });
    }

    pub(super) fn wheel(&mut self, e: &ScrollWheelEvent, _: &mut Window, _: &mut Context<Self>) {
        let (x, y) = self.css(e.position);
        let (dx, dy) = match e.delta {
            ScrollDelta::Pixels(p) => (f32::from(p.x) / self.zoom, f32::from(p.y) / self.zoom),
            ScrollDelta::Lines(l) => (l.x * LINE_PX, l.y * LINE_PX),
        };
        let (dx, dy) = (dx.round() as i32, dy.round() as i32);
        if (dx, dy) != (0, 0) {
            self.send(Cmd::Wheel {
                id: self.tab.id,
                x,
                y,
                dx,
                dy,
                mods: wire_mods(&e.modifiers),
            });
        }
    }
}
