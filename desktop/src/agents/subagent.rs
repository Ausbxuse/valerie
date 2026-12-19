//! A subagent's card in the thread: its line (bot icon, its type, the task, a loader while it
//! works, "· N steps" once done); while it works and is closed, what it does now; open, its own
//! rows hung under the line.

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};
use valerie_proto::Role;

use super::rows::{Ctx, hanging, render};
use super::step_line::{line_frame, step_line};
use super::steps::{Step, rows};
use crate::theme::size::{CODE_RADIUS, STEP_PAD, cp};

pub fn card(step: &Step, cx: &Ctx) -> AnyElement {
    let t = cx.theme;
    let Some(sub) = &step.subagent else {
        return div().into_any_element();
    };
    let is_open = step.expandable() && cx.open.contains(&step.key);
    let calls = sub.steps.iter().filter(|m| m.role == Role::Tool).count();
    let mut line_step = step.clone();
    if !sub.running && calls > 0 {
        line_step.detail = format!("{calls} step{}", if calls == 1 { "" } else { "s" });
    }
    let now = (!is_open && sub.running)
        .then(|| sub.steps.iter().rev().find(|m| !m.text.trim().is_empty()))
        .flatten()
        .map(|m| {
            let words = m.text.lines().next().unwrap_or_default().to_string();
            line_frame(t).pl(px(cp(24.0))).child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .child(words),
            )
        });
    let inner = cx.revealed(&step.key, is_open, || {
        let rows = rows(&sub.steps);
        let els = rows.iter().enumerate().map(|(i, row)| {
            let prev = i.checked_sub(1).map(|p| &rows[p]);
            render(row, prev, cx, &Default::default())
        });
        hanging(t).children(els)
    });
    div()
        .flex()
        .flex_col()
        .my(px(cp(4.0)))
        .px(px(STEP_PAD()))
        .py(px(cp(2.0)))
        .rounded(px(CODE_RADIUS()))
        .border_1()
        .border_color(t.line)
        .child(
            div()
                .px(px(STEP_PAD()))
                .child(step_line(&line_step, is_open, cx)),
        )
        .children(now)
        .children(inner)
        .into_any_element()
}
