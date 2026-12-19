//! A terminal column: one tmux session over control mode, its active pane drawn on the column's page; keys, paste and the wheel go to it, and it fits tmux to the column's size.

use std::{cell::Cell, rc::Rc};

use futures::channel::mpsc::UnboundedReceiver;
use gpui::{
    Bounds, Context, EventEmitter, FocusHandle, Focusable, KeyDownEvent, Pixels, ScrollWheelEvent,
    Subscription, Task, Window, canvas, div, point, prelude::*, px,
};

use super::here::{Alert, Here};
use super::keys::{self, Input};
use super::link::{self, Link};
use super::paint::{self, Frame};
use super::palette::Palette;
use super::pump::{read, settle_soon};
use super::screen::Screen;
use super::session::{Mirror, Out, Session};
use crate::theme::{Theme, size as sz};
use valerie_proto::PaneAt;

/// The session ended (its last shell exited) or tmux went away: the column can close.
pub struct Exited;

pub struct TermView {
    pub(super) screen: Screen,
    pub(super) session: Session,
    link: Option<Link>,
    pub(super) focus: FocusHandle,
    pub(super) cell_w: f32,
    /// The input method's text being composed.
    pub(super) preedit: String,
    /// Wheel lines not yet scrolled (a touchpad sends fractions).
    wheel: f32,
    /// Where the grid's top-left cell was last painted.
    pub(super) origin: Rc<Cell<gpui::Point<Pixels>>>,
    /// The shown pane's program and folder, and the folder's git state while it is followed.
    pub(super) here: Here,
    /// Copy mode, hints or the C-f prefix, when one has the keyboard.
    pub(super) mode: super::modes::Mode,
    pub(super) pointer: super::mouse::Pointer,
    _reader: Task<()>,
    _subs: [Subscription; 2],
}

impl EventEmitter<Exited> for TermView {}
impl EventEmitter<crate::files::view::OpenFile> for TermView {}

impl Focusable for TermView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl TermView {
    /// Attaches to `session` on the app's terminal server, creating it (a login shell in `cwd`,
    /// else the home folder) if it doesn't exist.
    pub fn new(
        session: &str,
        cwd: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let linked = Link::spawn(link::SERVER, session, cwd);
        Self::build(linked, Session::default(), window, cx)
    }

    /// Shows `at`, another tmux's pane (an agent's own), live: keys go to it and it is sized to
    /// the column; when the view goes, the window gets back the size it had.
    pub fn mirror(at: &PaneAt, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pane = at.pane.clone();
        let session = Session::mirror(Mirror {
            pane,
            window: at.window.clone(),
        });
        let back = session.size_line(at.cols, at.rows);
        let linked = Link::mirror(at).map(|(mut link, rx)| {
            link.on_close(vec![back]);
            (link, rx)
        });
        Self::build(linked, session, window, cx)
    }

    /// The column closed: its own window and session end with the link (`Link::end_on_close`).
    pub fn end_shell(&mut self) {
        let own = self.session.own();
        if let Some(link) = self.link.as_mut() {
            link.end_on_close(own);
        }
    }

    /// The view over `link` (tmux's lines on its channel), shown as `session` says.
    pub(super) fn build(
        linked: std::io::Result<(Link, UnboundedReceiver<Vec<u8>>)>,
        session: Session,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        let _subs = crate::typed::focus_redraws(&focus, window, cx);
        let (link, reader) = match linked {
            Ok((link, rx)) => (Some(link), read(rx, cx)),
            Err(e) => {
                eprintln!("valerie: can't start tmux: {e}");
                (None, Task::ready(()))
            }
        };
        let mut view = TermView {
            screen: Screen::new(80, 24),
            session,
            link,
            focus,
            cell_w: paint::cell_width(window),
            preedit: String::new(),
            wheel: 0.0,
            origin: Rc::default(),
            here: Here::default(),
            mode: Default::default(),
            pointer: Default::default(),
            _reader: reader,
            _subs,
        };
        let start = view.session.start();
        view.apply(start, cx);
        view
    }

    pub(super) fn apply(&mut self, outs: Vec<Out>, cx: &mut Context<Self>) {
        for out in outs {
            match out {
                Out::Send(line) => {
                    if let Some(link) = self.link.as_mut()
                        && link.send(&line).is_err()
                    {
                        self.link = None;
                    }
                }
                Out::Feed(bytes) => {
                    if self.screen.feed(&bytes) {
                        cx.emit(Alert);
                    }
                    let replies = std::mem::take(&mut self.screen.replies);
                    if !replies.is_empty() {
                        let outs = self.session.commands(keys::hex_lines(&replies));
                        self.apply(outs, cx);
                    }
                }
                Out::Reload(snapshot) => self.screen.reload(&snapshot),
                Out::Printed => settle_soon(cx),
                Out::Here { program, dir } => self.moved(program, dir, cx),
                Out::Answer(a) => self.answered(a),
                Out::Exited => {
                    self.link = None;
                    cx.emit(Exited);
                }
            }
        }
        cx.notify();
    }

    /// The last `n` lines on its screen.
    pub fn tail(&self, n: usize) -> Vec<String> {
        self.screen.tail(n)
    }

    /// Commands typed into the pane: the view returns to the bottom.
    pub(super) fn type_lines(&mut self, lines: Vec<String>, cx: &mut Context<Self>) {
        self.screen.scroll_to_bottom();
        let outs = self.session.commands(lines);
        self.apply(outs, cx);
    }

    /// The grid that fits the column, in cells; tmux is told when it changes.
    fn fit(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        let cells = |room: Pixels, pad: f32, cell: f32| {
            let n = ((f32::from(room) - 2.0 * pad) / cell).floor().max(1.0);
            n.min(f32::from(u16::MAX)) as u16
        };
        let cols = cells(bounds.size.width, sz::TERM_PAD_X, self.cell_w);
        let rows = cells(bounds.size.height, sz::TERM_PAD_Y, sz::TERM_LINE);
        let outs = self.session.resize(cols, rows);
        if !outs.is_empty() {
            self.apply(outs, cx);
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        crate::keys::log::note(|| "  terminal".into());
        let k = super::input::key(ev);
        if self.mode_key(&k, window, cx) {
            cx.stop_propagation();
            return;
        }
        match keys::input(&k) {
            Input::Send(line) => self.type_lines(vec![line], cx),
            Input::Paste => {
                let text = cx.read_from_clipboard().and_then(|c| c.text());
                let bracketed = self.screen.bracketed_paste();
                let lines = keys::paste_lines(text.as_deref().unwrap_or(""), bracketed);
                self.type_lines(lines, cx);
            }
            Input::Text | Input::Ignore => return,
        }
        cx.stop_propagation();
    }

    /// The wheel scrolls the scrollback; a full-screen program gets arrow keys instead.
    fn on_wheel(&mut self, ev: &ScrollWheelEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.glides(ev, cx) {
            return;
        }
        self.wheel += f32::from(ev.delta.pixel_delta(px(sz::TERM_LINE)).y) / sz::TERM_LINE;
        let lines = self.wheel.trunc() as i32;
        if lines == 0 {
            return;
        }
        self.wheel -= lines as f32;
        if self.report_wheel(lines, ev.position, cx) {
            return;
        }
        if self.screen.alt_screen() {
            let key = if lines > 0 { "Up" } else { "Down" };
            let line = format!("send-keys -N {} {key}", lines.unsigned_abs());
            let outs = self.session.commands(vec![line]);
            self.apply(outs, cx);
        } else {
            self.screen.scroll(lines);
            cx.notify();
        }
    }

    /// The scrollback follows the wheel's pixels (a notch three rows, a touchpad 1:1), drawn
    /// with a part row; a full-screen program, copy mode or mouse reports take whole lines.
    fn glides(&mut self, ev: &ScrollWheelEvent, cx: &mut Context<Self>) -> bool {
        let history = self.screen.mouse_reports().is_none() && !self.screen.alt_screen();
        if !history || !matches!(self.mode, super::modes::Mode::Live) {
            return false;
        }
        let dpx = f32::from(ev.delta.pixel_delta(px(3.0 * sz::TERM_LINE)).y);
        self.screen.glide(dpx, sz::TERM_LINE);
        cx.notify();
        true
    }
}

impl Render for TermView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = Theme::current(window);
        let focused = self.focus.is_focused(window) && window.is_window_active();
        let pal = Palette::new(&theme);
        let frame = Frame::new(&self.screen.term, &pal, focused, self.cell_w);
        let frame = frame.with_preedit(&self.preedit);
        let frac = super::glide::snapped(self.screen.frac, window.scale_factor());
        let mut frame = frame.with_lead(&self.screen.term, &pal, frac);
        frame.pictures = self.screen.frame_pictures(frame.rows.len());
        let (view, origin) = (cx.entity(), self.origin.clone());
        let grid = canvas(
            move |bounds, _, cx| {
                let view = view.clone();
                cx.defer(move |cx| view.update(cx, |v, cx| v.fit(bounds, cx)));
            },
            move |bounds, _, window, cx| {
                let at = bounds.origin + point(px(sz::TERM_PAD_X), px(sz::TERM_PAD_Y));
                origin.set(at);
                frame.paint(at, window, cx);
            },
        )
        .size_full();
        let input = crate::typing::input_layer(self.focus.clone(), cx.entity());
        let page = div()
            .size_full()
            .relative()
            .track_focus(&self.focus)
            .key_context("Terminal")
            .on_key_down(cx.listener(Self::on_key))
            .on_scroll_wheel(cx.listener(Self::on_wheel))
            .child(grid)
            .child(input)
            .children(self.mode_layer(&theme));
        super::mouse::mouse(page, self, &theme, cx)
    }
}
