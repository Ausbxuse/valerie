//! The mouse on the thread's text: a drag selects across rows to the character (and scrolls
//! the thread while held past its top or bottom), a double click a word, a triple click a
//! paragraph, list item or line of code, table or bubble, Shift-click extends; the release puts
//! it on the primary selection, Ctrl-c / `y` copy it, Esc clears it.

use std::time::Duration;

use gpui::{
    ClipboardItem, Context, DispatchPhase, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, Pixels, Point, Styled, Task, Window, canvas,
};

use super::mouse_sel::{self, Pos, Selection};
use super::prose_text::Sel;
use super::sel_hit::{hit, xy};
use super::sel_units::{self, Kind};
use super::view::AgentsView;

/// The mouse selection and the press under way.
#[derive(Default)]
pub struct Mouse {
    pub paint: Sel,
    press: Option<Press>,
}

struct Press {
    from: (f32, f32),
    moved: bool,
    /// A double / triple click's word or line, which the drag keeps whole.
    whole: Option<(Pos, Pos)>,
    /// The pointer as last seen.
    at: Point<Pixels>,
    /// Scrolls the thread while the pointer is held past its edge.
    edge: Option<Task<()>>,
}

impl AgentsView {
    /// What row `row`'s texts draw the selection with.
    pub(super) fn row_sel(&self, row: usize) -> Sel {
        Sel {
            row,
            ..self.select.mouse.paint.clone()
        }
    }

    /// A new frame: the code blocks drawn in it take a drag's pan. The texts' places stay: a
    /// row drawn afresh paints its own again (`prose_text::row_mark`), a kept one paints none.
    pub(super) fn sel_frame(&self) {
        super::code_pan::frame();
    }

    /// Left button down on the thread: on text a selection starts; elsewhere it goes.
    pub(super) fn sel_down(
        &mut self,
        ev: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.thread_focus, cx);
        let hits = self.select.mouse.paint.hits.clone();
        let flags = (true, ev.click_count < 2);
        let at = hit(&hits.borrow(), ev.position, flags, |r| self.row_now(r));
        let m = &mut self.select.mouse;
        m.paint.dragged.set(ev.click_count > 1);
        let Some(at) = at else {
            m.press = None;
            if m.paint.sel.take().is_some() {
                cx.notify();
            }
            return;
        };
        let whole = (ev.click_count > 1)
            .then(|| self.whole_at(at, ev.click_count))
            .flatten();
        let m = &mut self.select.mouse;
        m.paint.sel = match (whole, ev.modifiers.shift, m.paint.sel) {
            (Some((a, b)), _, _) => Some(Selection::at(a, b)),
            (None, true, Some(s)) => Some(Selection::at(s.anchor, at)),
            _ => Some(Selection::at(at, at)),
        };
        let (from, moved, edge) = (xy(ev.position), false, None);
        let at = ev.position;
        m.press = Some(Press {
            from,
            moved,
            whole,
            at,
            edge,
        });
        self.select.visual = None;
        cx.notify();
    }

    /// While a press is held: the pointer's moves and the release anywhere in the window (over
    /// the composer, past the thread's edge).
    pub(super) fn sel_listen(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        self.select.mouse.press.as_ref()?;
        let view = cx.entity().downgrade();
        let listen = move |_, _, window: &mut Window, _: &mut gpui::App| {
            let v = view.clone();
            window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    let _ = v.update(cx, |this, cx| this.sel_move(ev, window, cx));
                }
            });
            window.on_mouse_event(move |ev: &MouseUpEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble && ev.button == MouseButton::Left {
                    let _ = view.update(cx, |this, cx| this.sel_up(ev, window, cx));
                }
            });
        };
        Some(canvas(|_, _, _| {}, listen).absolute().size_0())
    }

    /// The word (two clicks) or the line (three) around `at`.
    fn whole_at(&self, at: Pos, clicks: usize) -> Option<(Pos, Pos)> {
        let units = sel_units::units(&self.rows, at.row);
        let u = units.into_iter().find(|u| u.ix == at.unit)?;
        let r = match clicks {
            2 => mouse_sel::word_at(&u.text, at.off),
            _ => mouse_sel::line_at(&u.text, u.kind == Kind::Lines, at.off),
        };
        let pos = |off| Pos { off, ..at };
        Some((pos(r.start), pos(r.end)))
    }

    pub(super) fn sel_move(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let held = ev.pressed_button == Some(MouseButton::Left);
        let Some(press) = self.select.mouse.press.as_mut().filter(|_| held) else {
            return;
        };
        if !press.moved && !mouse_sel::is_drag(press.from, xy(ev.position)) {
            return;
        }
        press.moved = true;
        press.at = ev.position;
        self.select.mouse.paint.dragged.set(true);
        self.sel_to(cx);
        // past the thread's top or foot, or near a wide code block's side (code_pan)
        if self.edge_speed() != 0.0 || super::code_pan::edge_pan(ev.position) {
            self.edge_start(cx);
        }
    }

    /// The drag's selection with the pointer where it was last seen.
    fn sel_to(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.select.mouse.press.as_ref().map(|p| p.at) else {
            return;
        };
        let hits = self.select.mouse.paint.hits.clone();
        let to = hit(&hits.borrow(), at, (false, true), |r| self.row_now(r));
        let m = &mut self.select.mouse;
        let Some(press) = m.press.as_ref() else {
            return;
        };
        let (Some(to), Some(sel)) = (to, m.paint.sel.as_mut()) else {
            return;
        };
        let new = match press.whole {
            // a word's or a line's drag keeps the first one whole, away from the pointer
            Some((a, b)) if to < a => Selection::at(b, to),
            Some((a, b)) => Selection::at(a, to.max(b)),
            None => Selection::at(sel.anchor, to),
        };
        if *sel != new {
            *sel = new;
            cx.notify();
        }
    }

    /// How far a frame the thread scrolls with the pointer where it is: past the top (< 0) or
    /// the bottom above the composer (> 0).
    fn edge_speed(&self) -> f32 {
        let Some(press) = self.select.mouse.press.as_ref() else {
            return 0.0;
        };
        let view = self.list.viewport_bounds();
        // the thread's top padding counts as its edge: the window ends just above it
        let top = f32::from(view.top()) + crate::theme::size::THREAD_TOP();
        let bottom = f32::from(view.bottom()) - self.composer_h.get();
        mouse_sel::edge_speed(f32::from(press.at.y), top, bottom)
    }

    /// Scrolls a step a frame while the drag stays past the edge.
    fn edge_start(&mut self, cx: &mut Context<Self>) {
        let Some(press) = self.select.mouse.press.as_mut() else {
            return;
        };
        if press.edge.is_some() {
            return;
        }
        press.edge = Some(cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(16))
                    .await;
                let go = this.update(cx, |this, cx| this.edge_step(cx));
                if !go.unwrap_or(false) {
                    break;
                }
            }
        }));
    }

    fn edge_step(&mut self, cx: &mut Context<Self>) -> bool {
        let v = self.edge_speed();
        let at = self.select.mouse.press.as_ref().map(|p| p.at);
        let panned = at.is_some_and(super::code_pan::edge_pan);
        if v == 0.0 && panned {
            self.sel_to(cx);
            cx.notify();
            return true;
        }
        if v == 0.0 {
            if let Some(p) = self.select.mouse.press.as_mut() {
                p.edge = None;
            }
            return false;
        }
        self.scroll(v);
        self.sel_to(cx);
        cx.notify();
        true
    }

    /// The release: a selection stays (on the primary selection); a click on text clears it.
    pub(super) fn sel_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let m = &mut self.select.mouse;
        if m.press.take().is_none() {
            return;
        }
        match m.paint.sel.filter(|s| !s.is_empty()) {
            Some(s) => {
                let text = sel_units::copy_text(&self.rows, &s);
                cx.write_to_primary(ClipboardItem::new_string(text));
            }
            None => m.paint.sel = None,
        }
        cx.notify();
    }

    /// Ctrl-c / `y` copy the mouse selection, Esc clears it; false: no selection or not theirs.
    pub(super) fn sel_key(&mut self, key: &str, ctrl: bool, cx: &mut Context<Self>) -> bool {
        let Some(sel) = self.select.mouse.paint.sel else {
            return false;
        };
        match key {
            "c" if ctrl => {}
            "y" if !ctrl => {}
            "escape" => {}
            _ => return false,
        }
        self.select.mouse.paint.sel = None;
        if key != "escape" {
            let text = sel_units::copy_text(&self.rows, &sel);
            // iter-864's mouse copy counts characters ("Copied 60 characters")
            let n = text.chars().count();
            self.copy_text(text, cx);
            self.say(&format!(
                "Copied {n} character{}",
                if n == 1 { "" } else { "s" }
            ));
        }
        cx.notify();
        true
    }
}
