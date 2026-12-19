//! The overview's sheet (iter-864's alttab/view): centred over the window, one row per window
//! (its name at the left in its agent's state colour), its columns as cards at their stage shape;
//! the selection is the ringed card. Its keys walk; letting go of Alt goes.

use gpui::{
    AnyElement, Context, EventEmitter, FocusHandle, Focusable, FontWeight, KeyDownEvent,
    ModifiersChangedEvent, Window, div, prelude::*, px,
};

use super::glimpse::Tone;
use super::model::{Card, Mark, Out, Overview, Row};
use crate::fonts;
use crate::icons;
use crate::picker::sheet::surface;
use crate::theme::{Theme, size};

/// Where the overview leaves to: window `0`, column `1`; or nowhere.
pub enum OverviewEvent {
    Go(usize, u64),
    Close,
}

pub struct OverviewView {
    model: Overview,
    focus: FocusHandle,
    /// Opened with Alt held: letting go of it goes.
    held: bool,
}

impl EventEmitter<OverviewEvent> for OverviewView {}

impl Focusable for OverviewView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl OverviewView {
    /// Over window `cur`, its card `col` focused.
    pub fn new(
        rows: Vec<Row>,
        cur: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        OverviewView {
            model: Overview::new(rows, cur, col),
            focus,
            held: window.modifiers().alt,
        }
    }

    fn on_key(&mut self, ev: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let k = &ev.keystroke;
        let key = if k.modifiers.shift && k.key == "tab" {
            "shift+tab".to_string()
        } else {
            k.key.clone()
        };
        cx.stop_propagation();
        let out = self.model.key(&key);
        self.leave(out, cx);
    }

    fn on_mods(&mut self, ev: &ModifiersChangedEvent, _: &mut Window, cx: &mut Context<Self>) {
        if ev.modifiers.alt {
            self.held = true;
        } else if self.held {
            let out = self.model.release();
            self.leave(out, cx);
        }
    }

    fn leave(&mut self, out: Out, cx: &mut Context<Self>) {
        match out {
            Out::Stay => cx.notify(),
            Out::Close => cx.emit(OverviewEvent::Close),
            Out::Go(r, c) => cx.emit(OverviewEvent::Go(r, c)),
        }
    }
}

impl Render for OverviewView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Alt let go before the sheet first drew (a quick Alt-Tab) reached no listener: go now,
        // to the window before, as iter-864's tap.
        if self.held && !window.modifiers().alt {
            self.held = false;
            let out = self.model.release();
            cx.on_next_frame(window, move |this, _, cx| this.leave(out, cx));
        }
        let t = Theme::current(window);
        let room = window.viewport_size().width / px(1.0)
            - size::RAIL_W()
            - 2.0 * size::OVERVIEW_MARGIN()
            - size::OVERVIEW_NAME();
        let m = &self.model;
        let rows = m.rows.iter().enumerate().map(|(ri, r)| {
            let on = ri == m.r;
            row(r, on.then_some(m.c), room, &t)
        });
        let body = surface(&t)
            .p(px(size::OVERVIEW_PAD()))
            .gap(px(size::OVERVIEW_GAP()))
            .font_family(fonts::SANS)
            .children(rows)
            .child(keys(&t));
        div()
            .id("overview")
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .on_modifiers_changed(cx.listener(Self::on_mods))
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .child(body)
    }
}

/// iter-864's keys line under the rows: each key in mono, then what it does.
fn keys(t: &Theme) -> gpui::Div {
    let kbd = |k: &'static str, what: &'static str| {
        div()
            .flex()
            .gap(px(3.0))
            .child(div().font_family(fonts::MONO).text_color(t.text_2).child(k))
            .child(what)
    };
    div()
        .flex()
        .gap(px(size::OVERVIEW_KEYS_GAP()))
        .mt(px(size::OVERVIEW_KEYS_TOP()))
        .text_size(px(size::CAPTION().0))
        .text_color(t.text_3)
        .child(kbd("j k", "session"))
        .child(kbd("h l", "window"))
        .child(kbd("Alt", "let go to open"))
        .child(kbd("Esc", "stay"))
}

/// One window: its name, then its cards, shrunk together when wider than `room`.
fn row(r: &Row, sel: Option<usize>, room: f32, t: &Theme) -> gpui::Div {
    let h = size::OVERVIEW_ROW();
    let colour = match r.mark {
        Mark::Work => t.mark_work,
        Mark::Asks => t.mark_need,
        Mark::Plain if sel.is_some() => t.text,
        Mark::Plain => t.text_2,
    };
    let name = div()
        .flex_none()
        .w(px(size::OVERVIEW_NAME()))
        .pr(px(8.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(size::OVERVIEW_NAME_FONT()))
        .text_color(colour)
        .when(sel.is_some(), |d| d.font_weight(FontWeight::MEDIUM))
        .child(r.name.clone());
    let gaps = size::OVERVIEW_GAP() * r.cards.len().saturating_sub(1) as f32;
    let total: f32 = r.cards.iter().map(|c| c.aspect * h).sum::<f32>() + gaps;
    let k = if total > room { room / total } else { 1.0 };
    let cards = r.cards.iter().enumerate();
    let cards = cards.map(|(ci, c)| card(c, c.aspect * h * k, sel == Some(ci), t));
    div()
        .flex()
        .items_center()
        .h(px(h))
        .child(name)
        .child(div().flex().gap(px(size::OVERVIEW_GAP())).children(cards))
}

/// A column's card: its last lines at its foot, or its kind's icon and words when it has none;
/// ringed when selected.
fn card(c: &Card, w: f32, on: bool, t: &Theme) -> AnyElement {
    let ring = if on { t.text } else { t.text.opacity(0.10) };
    let base = div()
        .flex_none()
        .w(px(w))
        .h(px(size::OVERVIEW_ROW()))
        .overflow_hidden()
        .rounded(px(size::OVERVIEW_CARD_R()))
        .bg(t.bg)
        .border_1()
        .border_color(ring)
        .flex()
        .flex_col()
        .justify_end()
        .px(px(6.0))
        .py(px(4.0));
    if !c.lines.is_empty() {
        let lines = c.lines.iter().map(|(tone, text)| line(*tone, text, t));
        let small = base.text_size(px(size::OVERVIEW_TEXT()));
        return small
            .line_height(px(size::OVERVIEW_LH()))
            .children(lines)
            .into_any_element();
    }
    let words = div()
        .flex()
        .items_center()
        .gap(px(4.0))
        .overflow_hidden()
        .whitespace_nowrap()
        .child(icons::icon(c.glyph).text_color(t.text_2))
        .child(c.label.clone());
    base.font_family(fonts::MONO)
        .text_size(px(size::OVERVIEW_FONT()))
        .text_color(if on { t.text } else { t.text_3 })
        .child(words)
        .into_any_element()
}

/// One preview line in its tone's colour and face.
fn line(tone: Tone, text: &str, t: &Theme) -> gpui::Div {
    let (colour, face) = match tone {
        Tone::Last => (t.text, fonts::SANS),
        Tone::Prose => (t.text_2, fonts::SANS),
        Tone::Tool => (t.text_3, fonts::MONO),
        Tone::Term => (t.text_2, fonts::MONO),
    };
    let l = div()
        .whitespace_nowrap()
        .overflow_hidden()
        .text_color(colour);
    l.font_family(face).child(text.to_string())
}
