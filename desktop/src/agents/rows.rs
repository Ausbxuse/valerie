//! One thread row drawn in iter-864's look: the user's bubble, a reply's prose, a step's quiet
//! line with its card, a fold's summary line with its steps, a quiet time line, the question;
//! and the gap above each row.
//!
//! API: `render(row, prev, &Ctx, &Sel) -> AnyElement`. `Ctx::open` holds the keys of the open steps
//! and folds (a fold's step keys too); its handlers get the row's key or the choice's key.

use std::collections::HashSet;
use std::rc::Rc;

use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Window, div, px,
};

use super::ask;
use super::bubble::bubble;
use super::copy::Copied;
use super::live;
use super::prose_el::reply;
use super::prose_text::Sel;
use super::step_line::{line_frame, step_el};
use super::steps::{Body, Row, Step};
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::{CHEVRON, COPY_ROW, GAP_AFTER_USER, GAP_PROSE, GAP_TO_USER, cp};

#[path = "peer.rs"]
mod peer;

pub type OnKey = Rc<dyn Fn(&str, &mut Window, &mut App)>;
pub type OnHover = Rc<dyn Fn(&str, bool, &mut Window, &mut App)>;

/// What every row draws with.
pub struct Ctx<'a> {
    pub open: &'a HashSet<String>,
    /// Bodies opening or shutting (none: they jump).
    pub reveal: Option<&'a super::reveal::Reveal>,
    pub theme: &'a Theme,
    pub copied: &'a Copied,
    /// The open agent, whose machine serves the pictures its messages carry.
    pub agent: Option<&'a valerie_proto::AgentId>,
    /// The open agent's folder: a reply's relative pictures are there, on its machine.
    pub cwd: Option<&'a str>,
    /// Device px per logical px: a sent picture is drawn at one image px per device px.
    pub scale: f32,
    /// Gets a clicked sent picture's route (the lightbox opens it).
    pub on_picture: OnKey,
    /// The asked choice Enter would take.
    pub ask_at: usize,
    /// The agent works (`Agents::busy`): a running step's loader turns only then.
    pub busy: bool,
    pub on_toggle: OnKey,
    /// Gets the clicked choice's key.
    pub on_answer: OnKey,
    /// The pointer entered (true) or left a step's line.
    pub on_hover: OnHover,
    /// Gets the key of the sent bubble whose pencil was clicked (Claude agents only).
    pub on_edit: Option<OnKey>,
    /// Gets the question a turn's redo puts back in the reply box.
    pub on_redo: Option<OnKey>,
}

/// Where a reply's pictures are: the agent's folder on its machine; a click opens the lightbox.
pub fn media(cx: &Ctx) -> super::prose_el::Media {
    super::prose_el::Media {
        dir: cx.cwd.map(Into::into),
        host: cx.agent.map(|a| a.host.clone()),
        open: Some(cx.on_picture.clone()),
    }
}

/// The space above `row`: 45.6 before the user's bubble, 32 after it, 0 between steps, 12.8
/// between prose and anything else.
pub fn gap(prev: Option<&Row>, row: &Row) -> f32 {
    let step = |b: &Body| matches!(b, Body::Step(_) | Body::Group { .. } | Body::Quiet(_));
    let user = |b: &Body| matches!(b, Body::User(_) | Body::Unsent(..));
    match (prev.map(|p| &p.body), &row.body) {
        (None, _) => 0.0,
        (Some(_), b) if user(b) => GAP_TO_USER(),
        // a bubble's copy row (4 + 32), or its note in the same room, is part of the space under it
        (Some(p), _) if user(p) => GAP_AFTER_USER() - COPY_ROW(),
        (Some(p), b) if step(p) && step(b) => 0.0,
        _ => GAP_PROSE(),
    }
}

/// `row` with its gap above.
/// `sel`: the row's share of the mouse selection.
pub fn render(row: &Row, prev: Option<&Row>, cx: &Ctx, sel: &Sel) -> AnyElement {
    let theme = cx.theme;
    let body = match &row.body {
        Body::User(text) => bubble(&row.key, text, None, cx, sel),
        Body::Unsent(text, note) => bubble(&row.key, text, Some(note), cx, sel),
        Body::Reply(text) => reply(text, theme, &row.key, cx.copied, (sel, &media(cx))),
        Body::Peer(from, text) => peer::block(from, text, &row.key, cx, sel),
        Body::Step(step) => step_el(step, cx),
        Body::Group { summary, steps } => group_el(&row.key, summary, steps, cx),
        Body::Quiet(words) if row.key == "live" && words.starts_with("Working") => {
            super::shimmer::line(words, theme)
        }
        Body::Quiet(words) => live::line(words, theme),
        Body::Foot { words, reply, ask } => {
            super::turn_foot::foot(&row.key, words, reply, ask.as_deref(), cx)
        }
        Body::Ask(a, age) => ask::block(a, (cx.ask_at, age), theme, cx.on_answer.clone()),
    };
    let el = div().w_full().pt(px(gap(prev, row))).child(body);
    // a sent bubble tells the view it is under the pointer (`e` edits that one)
    let Body::User(_) = row.body else {
        return el.into_any_element();
    };
    let (h, hover) = (row.key.clone(), cx.on_hover.clone());
    el.id(SharedString::from(format!("user-{h}")))
        .on_hover(move |on, window, cx| hover(&h, *on, window, cx))
        .into_any_element()
}

/// A fold's summary line with its chevron; open, its steps hang under a hairline, 8 + 16 in.
fn group_el(key: &str, summary: &str, steps: &[Step], cx: &Ctx) -> AnyElement {
    let theme = cx.theme;
    let is_open = cx.open.contains(key);
    let (k, toggle) = (key.to_string(), cx.on_toggle.clone());
    let (h, hover) = (key.to_string(), cx.on_hover.clone());
    let line = line_frame(theme)
        .id(SharedString::from(format!("group-{key}")))
        .gap(px(cp(4.0)))
        .cursor_pointer()
        .hover(|s| s.opacity(0.8))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
                .child(summary.to_string()),
        )
        .child(
            icon(if is_open { "chev-down" } else { "chev-right" })
                .size(px(CHEVRON()))
                .text_color(theme.text_3),
        )
        .on_hover(move |on, window, cx| hover(&h, *on, window, cx))
        .on_click(move |_, window, cx| toggle(&k, window, cx));
    let nested = cx.revealed(key, is_open, || {
        hanging(theme).children(steps.iter().map(|s| step_el(s, cx)))
    });
    div()
        .flex()
        .flex_col()
        .child(line)
        .children(nested)
        .into_any_element()
}

/// Rows hung under a step: a hairline on the left, 8 + 16 in.
pub fn hanging(theme: &Theme) -> gpui::Div {
    div()
        .mt(px(cp(4.0)))
        .mb(px(cp(16.0)))
        .ml(px(cp(8.0)))
        .pl(px(cp(16.0)))
        .border_l_1()
        .border_color(theme.line)
        .flex()
        .flex_col()
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
