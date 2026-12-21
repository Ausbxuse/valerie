//! A step's quiet line (kind icon, verb, label, "· detail", +a −r on an edit, a chevron on
//! hover, a turning loader while it runs) and, open, its body: the output, the diff, or the
//! subagent's card.

use std::time::Duration;

use gpui::{
    AnyElement, Div, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, Transformation, div, percentage, prelude::FluentBuilder,
    px,
};
use valerie_proto::agents::{ToolKind, ToolState};

use super::prose_el::code_card;
use super::rows::Ctx;
use super::steps::Step;
use super::{diff, subagent};
use crate::fonts::{MONO, SANS};
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::{
    CHEVRON, STEP_FONT, STEP_H, STEP_ICON, STEP_LINE, STEP_MONO, STEP_PAD, STEP_RADIUS, cp,
};

/// A step's line and, when open, its body 4 under it and 16 above the next.
pub fn step_el(step: &Step, cx: &Ctx) -> AnyElement {
    if step.subagent.is_some() {
        return subagent::card(step, cx);
    }
    let is_open = step.expandable() && cx.open.contains(&step.key);
    let body = cx.revealed(&step.key, is_open, || {
        let card = match &step.diff {
            Some(d) if !d.lines.is_empty() => {
                diff::card(&step.key, &step.label, d, cx.theme, cx.copied)
            }
            _ if step.kind == ToolKind::Execute && !step.command.trim().is_empty() => {
                super::cmd_box::card(step, cx.theme).into_any_element()
            }
            _ => code_card(&step.body(), cx.theme).into_any_element(),
        };
        div().pt(px(cp(4.0))).pb(px(cp(16.0))).child(card)
    });
    div()
        .flex()
        .flex_col()
        .child(step_line(step, is_open, cx))
        .children(body)
        .into_any_element()
}

fn kind_icon(step: &Step) -> &'static str {
    if step.subagent.is_some() {
        return "bot";
    }
    match step.kind {
        ToolKind::Read => "read",
        ToolKind::Edit => "pencil",
        ToolKind::Search => "search",
        ToolKind::Execute => "terminal",
        ToolKind::Think => "sparkle",
        ToolKind::Fetch => "globe",
        ToolKind::Other => "tool",
    }
}

/// The quiet line: kind icon, verb, label (mono for a command), "· detail", a chevron on
/// hover when it opens, and a turning loader while it runs (not a command's).
pub fn step_line(step: &Step, is_open: bool, cx: &Ctx) -> AnyElement {
    let theme = cx.theme;
    let failed = step.state == ToolState::Failed;
    let cancelled = step.state == ToolState::Cancelled;
    let group = SharedString::from(format!("step-{}", step.key));
    let expandable = step.expandable();
    let (h, hover) = (step.key.clone(), cx.on_hover.clone());
    let line = line_frame(theme)
        .id(SharedString::from(format!("line-{}", step.key)))
        .group(group.clone())
        .px(px(STEP_PAD()))
        .mx(px(-STEP_PAD()))
        .rounded(px(STEP_RADIUS()))
        .child(
            icon(if cancelled { "stop" } else { kind_icon(step) })
                .size(px(STEP_ICON()))
                .text_color(if failed { theme.red } else { theme.text_3 }),
        )
        .child(words(step, theme))
        .when(expandable, |d| {
            let chevron = icon(if is_open { "chev-down" } else { "chev-right" })
                .size(px(CHEVRON()))
                .text_color(theme.text_3);
            d.child(chevron.when(!is_open, |c| {
                c.opacity(0.0).group_hover(group, |s| s.opacity(1.0))
            }))
        })
        .child(div().flex_1())
        // a running command says so in its own box (the user: no extra spinner for it)
        .when(
            cx.busy && step.state == ToolState::Running && step.kind != ToolKind::Execute,
            |d| d.child(loader(theme, CHEVRON())),
        )
        .on_hover(move |on, window, cx| hover(&h, *on, window, cx));
    if !expandable {
        return line.into_any_element();
    }
    let (key, toggle) = (step.key.clone(), cx.on_toggle.clone());
    let fill = theme.hover;
    line.cursor_pointer()
        .hover(move |s| s.bg(fill))
        .on_click(move |_, window, cx| toggle(&key, window, cx))
        .into_any_element()
}

/// The verb, the label, the detail and an edit's counts on one baseline.
/// A command in its shell colours (nvim's, as a code card's; plain until they are back), moved
/// halfway to the row's text colour as iter-864's (`syntax::quieted`), other labels as they are.
/// A cancelled step's stays quiet.
fn label_text(step: &Step, theme: &Theme) -> AnyElement {
    let shell = step.mono && step.kind == ToolKind::Execute && step.state != ToolState::Cancelled;
    let first = step.label.lines().next().unwrap_or_default().to_owned();
    let spans = shell
        .then(|| crate::syntax::spans("bash", &[first.as_str()], theme.dark))
        .flatten();
    match spans {
        Some(block) => {
            let quiet = block
                .first()
                .map(|s| crate::syntax::quieted(s, theme.text_2, crate::syntax::QUIET));
            crate::syntax::line(&first, quiet.as_ref())
        }
        None => step.label.clone().into_any_element(),
    }
}

fn words(step: &Step, theme: &Theme) -> Div {
    let label = div()
        .flex_shrink()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
        .text_color(if step.state == ToolState::Cancelled {
            theme.text_3
        } else {
            theme.text_2
        })
        .when(step.mono, |d| {
            d.font_family(MONO).text_size(px(STEP_MONO()))
        })
        .child(label_text(step, theme));
    let detail_colour = if step.state == ToolState::Failed {
        theme.red
    } else {
        theme.text_3
    };
    let quiet = |d: Div| d.flex_none().whitespace_nowrap();
    div()
        .flex()
        .items_baseline()
        .gap(px(cp(8.0)))
        .min_w_0()
        .flex_shrink()
        .when(!step.verb.is_empty(), |d| {
            d.child(
                quiet(div())
                    .text_color(theme.text_2)
                    .child(step.verb.clone()),
            )
        })
        .child(label)
        .when(!step.detail.is_empty(), |d| {
            let detail = format!("· {}", step.detail);
            d.child(quiet(div()).text_color(detail_colour).child(detail))
        })
        .when_some(
            step.diff.as_ref().filter(|d| d.added + d.removed > 0),
            |d, diff| {
                let count = |n: u32, sign: &str, on| {
                    let colour = if n > 0 { on } else { theme.text_3 };
                    quiet(div()).text_color(colour).child(format!("{sign}{n}"))
                };
                d.child(
                    quiet(div())
                        .flex()
                        .gap(px(cp(4.0)))
                        .child(count(diff.added, "+", theme.green))
                        .child(count(diff.removed, "−", theme.red)),
                )
            },
        )
}

/// One turn of the loader.
pub const TURN: Duration = Duration::from_secs(1);

/// The loader arc, turning once a second while its step runs, on the marks' 30 fps clock
/// (`motion::mark_clock`) as a view of its own (`mover::mover`: a tick draws only the loader):
/// its angle from the time, so every loader on screen turns alike, with no 36-degree jumps.
/// Nothing ticks once no step runs.
pub fn loader(theme: &Theme, side: f32) -> AnyElement {
    let accent = theme.accent;
    let draw = move || {
        let t = crate::motion::phase(std::time::Instant::now(), TURN);
        let arc = icon("loader")
            .size(px(side))
            .text_color(accent)
            .with_transformation(Transformation::rotate(percentage(t)));
        div()
            .relative()
            .flex_none()
            .child(arc)
            .child(crate::motion::mark_clock().absolute().size_0())
            .into_any_element()
    };
    crate::mover::mover("loader", draw).into_any_element()
}

/// A step line's box: 25.6 high, Geist 12.8/19.2 in text_3, items 8 apart.
pub fn line_frame(theme: &Theme) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(cp(8.0)))
        .h(px(STEP_H()))
        .font_family(SANS)
        .text_size(px(STEP_FONT()))
        .line_height(px(STEP_LINE()))
        .text_color(theme.text_3)
}
