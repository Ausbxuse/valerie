//! The control at a settings row's right edge, as iter-864's sheet drew it (segmented choice,
//! switch, slider with its value and a tick at the default, − value +), and its clicks
//! (taken as the button goes down: a row grows as it is focused, which moves its control).

use gpui::{
    AnyElement, BoxShadow, Context, Div, MouseButton, MouseDownEvent, div, hsla, point, prelude::*,
    px,
};

use super::SettingsView;
use super::draw::{CHIP, line, well};
use super::pages::{Control, Setting};
use super::row::{ring, round};
use crate::fonts::MONO;
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::cp;

fn drop(alpha: f32, y: f32, blur: f32) -> BoxShadow {
    BoxShadow {
        color: hsla(0.0, 0.0, 0.0, alpha),
        offset: point(px(0.0), px(y)),
        blur_radius: px(blur),
        spread_radius: px(0.0),
    }
}

impl SettingsView {
    /// Row `i`'s control at value `v` (`on`: the row is focused).
    pub(super) fn control(
        &self,
        s: &'static Setting,
        v: Option<&str>,
        (i, on): (usize, bool),
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let step = |by: isize| {
            cx.listener(move |v: &mut Self, _: &MouseDownEvent, _, cx| {
                v.row = i;
                v.change(by, cx);
                cx.notify();
            })
        };
        match s.control {
            Control::Choice(_) => self.segmented(s, v, t, cx).into_any_element(),
            Control::Switch => {
                let knob = switch(s.on(v), t)
                    .id("switch")
                    .on_mouse_down(MouseButton::Left, step(1));
                knob.into_any_element()
            }
            Control::Slider { .. } => slider(s, v, on, t).into_any_element(),
            Control::Seconds { .. } => {
                let sign = |name| {
                    let mark = icon(name).size(px(cp(12.0))).text_color(t.text_2);
                    round(t).id(name).child(mark)
                };
                let value = mono(t)
                    .min_w(px(cp(76.0)))
                    .flex()
                    .justify_center()
                    .whitespace_nowrap();
                div()
                    .flex()
                    .items_center()
                    .gap(px(cp(4.0)))
                    .child(sign("minus").on_mouse_down(MouseButton::Left, step(-1)))
                    .child(value.child(s.label(v)))
                    .child(sign("plus").on_mouse_down(MouseButton::Left, step(1)))
                    .into_any_element()
            }
        }
    }

    fn segmented(
        &self,
        s: &'static Setting,
        v: Option<&str>,
        t: &Theme,
        cx: &mut Context<Self>,
    ) -> Div {
        let Control::Choice(values) = s.control else {
            return div();
        };
        let at = s.index(v);
        let seg = |(i, (value, label)): (usize, &'static (&str, &str))| {
            let put = cx.listener(move |v: &mut Self, _: &MouseDownEvent, _, cx| {
                v.put(s, value.to_string(), cx);
                cx.notify();
            });
            div()
                .id(*value)
                .px(px(cp(10.0)))
                .py(px(cp(1.0)))
                .rounded(px(CHIP()))
                .text_size(px(cp(12.5)))
                .line_height(px(cp(20.0)))
                .whitespace_nowrap()
                .text_color(if i == at { t.text } else { t.text_2 })
                .when(i == at, |d| {
                    d.bg(chosen(t))
                        .border_1()
                        .border_color(line(t))
                        .shadow(vec![drop(0.18, 1.0, 2.0)])
                })
                .on_mouse_down(MouseButton::Left, put)
                .child(*label)
        };
        div()
            .flex()
            .gap(px(cp(2.0)))
            .p(px(cp(2.0)))
            .rounded(px(CHIP()))
            .bg(well(t))
            .children(values.iter().enumerate().map(seg))
    }
}

/// The chosen segment, raised off its well.
fn chosen(t: &Theme) -> gpui::Hsla {
    match t.dark {
        true => hsla(0.0, 0.0, 0.212, 1.0),
        false => gpui::white(),
    }
}

/// A control's value.
fn mono(t: &Theme) -> Div {
    div()
        .font_family(MONO)
        .text_size(px(cp(12.0)))
        .line_height(px(cp(20.0)))
        .text_color(t.text)
}

/// An empty track's fill.
fn track(t: &Theme) -> gpui::Hsla {
    match t.dark {
        true => gpui::white().opacity(0.14),
        false => gpui::black().opacity(0.12),
    }
}

fn knob(t: &Theme) -> gpui::Hsla {
    match t.dark {
        true => hsla(0.0, 0.0, 0.95, 1.0),
        false => gpui::white(),
    }
}

fn switch(on: bool, t: &Theme) -> Div {
    let knob = div()
        .absolute()
        .top(px(cp(2.0)))
        .left(px(cp(if on { 20.0 } else { 2.0 })))
        .size(px(cp(18.0)))
        .rounded_full()
        .bg(if on && t.dark { t.bg } else { knob(t) })
        .shadow(vec![drop(0.3, 1.0, 2.0)]);
    div()
        .w(px(cp(40.0)))
        .h(px(cp(22.0)))
        .flex_none()
        .relative()
        .rounded_full()
        .bg(if on { t.accent } else { track(t) })
        .child(knob)
}

/// The track (140 wide, its fill in the accent), the knob, a tick at the default, the value.
fn slider(s: &Setting, v: Option<&str>, focused: bool, t: &Theme) -> Div {
    let tw = cp(140.0);
    let (f, d) = (s.fraction(v), s.fraction(None));
    let mark = |x: f32| div().absolute().left(px(x)).rounded(px(cp(2.0)));
    let knob = mark(tw * f - cp(8.0))
        .top(px(-cp(6.0)))
        .size(px(cp(16.0)))
        .rounded_full()
        .bg(knob(t))
        .border_1()
        .border_color(gpui::black().opacity(0.2))
        .when(focused, |k| k.border_2().border_color(ring(t)));
    let tick = mark(tw * d - cp(1.0))
        .top(px(-cp(2.0)))
        .w(px(cp(2.0)))
        .h(px(cp(8.0)))
        .bg(t.text_3.opacity(0.7));
    let fill = mark(0.0).top_0().h_full().w(px(tw * f)).bg(t.accent);
    let track = div()
        .w(px(tw))
        .h(px(cp(4.0)))
        .relative()
        .rounded(px(cp(2.0)))
        .bg(track(t))
        .child(fill)
        .child(tick)
        .child(knob);
    let value = mono(t).min_w(px(cp(52.0))).flex().justify_end();
    div()
        .flex()
        .items_center()
        .gap(px(cp(12.0)))
        .child(track)
        .child(value.child(s.label(v)))
}
