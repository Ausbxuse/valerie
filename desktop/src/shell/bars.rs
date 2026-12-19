//! The bars' looks (iter-864's bbar): a column's header line (its icon, the mode word in its
//! colour, where, an agent's subagents meter, state capsule (working: its time shimmers); quiet at
//! 55 % when the column isn't focused) and the system bar along the window's foot (the host tabs
//! on its left, the status corner on its right).

use std::time::{Duration, Instant};

use gpui::{
    Animation, AnimationExt, AnyElement, Div, ElementId, FontWeight, Hsla, div, prelude::*, px,
    relative,
};

use super::bar_path::path_el;
use super::column::{Header, State, Tint};
use crate::agents::shimmer;
use crate::git::status::{Count, GitStatus};
use crate::term::modes::PREFIX_TIMEOUT;
use crate::theme::status::mode_colour;
use crate::theme::{Theme, size};
use crate::{fonts, icons};

/// Whether the server answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Link {
    Connecting,
    Up,
    Down,
}

fn row(h: f32) -> Div {
    div()
        .h(px(h))
        .w_full()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(size::BAR_GAP()))
        .px(px(size::BAR_SIDE()))
        .text_size(px(size::BAR_TEXT()))
        .whitespace_nowrap()
        .overflow_hidden()
}

fn capsule(text: String, fill: Hsla, ink: Hsla) -> Div {
    capsule_box(fill, ink).child(text)
}

fn capsule_box(fill: Hsla, ink: Hsla) -> Div {
    div()
        .flex_none()
        .flex()
        .items_center()
        .h(px(size::CAPSULE_H()))
        .px(px(size::CAPSULE_PAD()))
        .rounded(px(size::CAPSULE_RADIUS()))
        .text_size(px(size::CAPSULE_TEXT()))
        .bg(fill)
        .text_color(ink)
}

fn tinted(theme: &Theme, text: String, colour: Hsla) -> Div {
    capsule(text, colour.opacity(theme.capsule_tint), colour)
}

/// The header's mode word in `colour`, the C-f prefix's countdown under it while `armed`.
fn mode_el(mode: &'static str, armed: Option<Instant>, colour: Hsla) -> Div {
    let word = div()
        .relative()
        .child(mode)
        .children(armed.map(|at| countdown(at, colour)));
    div()
        .flex_none()
        .min_w(px(size::MODE_W()))
        .font_family(fonts::MONO)
        .text_size(px(size::MODE_TEXT()))
        .font_weight(FontWeight::MEDIUM)
        .text_color(colour)
        .child(word)
}

/// A column's header; an unfocused one is quiet: muted, its state as plain words.
/// `unsaved`: a green dot after the file's name (iter-864's dirty_dot), focused or not.
/// `armed`: when its C-f prefix was armed, while it is (a bar under PRFX shrinks to nothing).
pub fn header(
    h: &Header,
    icon: &str,
    unsaved: bool,
    armed: Option<Instant>,
    focused: bool,
    theme: &Theme,
) -> Div {
    let colour = if focused {
        mode_colour(h.mode, theme)
    } else {
        theme.bar_muted
    };
    let mode = mode_el(h.mode, armed, colour);
    let path = path_el(&h.place, unsaved, theme);
    let state = h.state.as_ref().map(|s| said(s, focused, theme));
    let subs = (h.subs.as_ref().filter(|_| focused)).map(|s| super::bar_subs::meter(s, theme));
    let notes = h.notes.iter().filter(|_| focused);
    let notes = notes.map(|n| said(n, true, theme).flex_shrink().min_w_0().truncate());
    let tally = h.tally.iter().zip([
        ("x", theme.status().del),
        ("triangle-alert", theme.status().change),
    ]);
    let tally = tally.filter(|(n, _)| **n > 0 && focused);
    let tally = tally.map(|(n, (icon, colour))| {
        let mark = icons::icon(icon).size(px(size::CAPSULE_TEXT()));
        capsule_box(colour.opacity(theme.capsule_tint), colour)
            .gap(px(size::GIT_GAP() * 0.6))
            .child(mark.text_color(colour))
            .child(n.to_string())
    });
    let caps = h.caps.iter().map(|c| match focused {
        true => capsule(c.clone(), theme.capsule, theme.text_2),
        false => div().flex_none().child(c.clone()),
    });
    let git = h.git.as_ref().map(|g| git(g, focused, theme));
    // iter-864's headicon: the column's app icon in the state's colour, half a pixel low.
    let lead = (!icon.is_empty()).then(|| {
        icons::icon(icon)
            .size(px(size::HEAD_ICON()))
            .relative()
            .top(px(size::HEAD_ICON_NUDGE()))
            .text_color(icon_colour(h, unsaved, theme))
    });
    // A focused header's hairline is drawn over its foot, so focus moves no row.
    let edge = div()
        .absolute()
        .left_0()
        .right_0()
        .bottom_0()
        .h(px(size::HAIRLINE))
        .bg(theme.edge);
    row(size::SHEET_HEADER())
        .relative()
        .text_color(theme.bar_muted)
        .when(!focused, |r| r.opacity(theme.quiet))
        .when(focused, |r| r.child(edge))
        .children(lead)
        .when(!h.mode.is_empty(), |r| r.child(mode).child(path))
        .children(git)
        .children(notes)
        .child(div().flex_1())
        .children(tally)
        .children(caps)
        .children(subs)
        .children(state)
}

/// Words in their tint: a capsule, or plain words for the capsule-less tints (and when quiet).
fn said(s: &State, focused: bool, theme: &Theme) -> Div {
    let words = |colour: Hsla| div().flex_none().text_color(colour).child(s.text.clone());
    if !focused {
        return div().flex_none().child(s.text.clone());
    }
    match s.tint {
        Tint::Plain => capsule(s.text.clone(), theme.capsule, theme.text_2),
        Tint::Work => {
            let (work, band, text) = (theme.status().work, theme.text, s.text.clone());
            let draw = move || {
                let sheen = shimmer::sheen(&text, text.len(), work, band);
                shimmer::swept(sheen).into_any_element()
            };
            let sheen = crate::mover::mover("sheen", draw);
            capsule_box(work.opacity(theme.capsule_tint), work).child(sheen)
        }
        Tint::Asks => tinted(theme, s.text.clone(), theme.status().change),
        Tint::Fail => tinted(theme, s.text.clone(), theme.status().del),
        Tint::Quiet => words(theme.text_2),
        Tint::Faint => words(theme.text_3),
        Tint::Accent => words(theme.accent),
        Tint::Error => words(theme.red),
        Tint::Warning => words(theme.yellow),
    }
}

/// iter-864's prefix countdown: a thin bar under the word, from its full width to nothing over
/// `PREFIX_TIMEOUT` (left end fixed); a re-arm starts a new one.
fn countdown(at: Instant, colour: Hsla) -> AnyElement {
    let span = PREFIX_TIMEOUT.saturating_sub(at.elapsed());
    let left = span.as_secs_f32() / PREFIX_TIMEOUT.as_secs_f32();
    let id = ElementId::Name(format!("prfx-{at:?}").into());
    div()
        .absolute()
        .left_0()
        .bottom(px(-size::PRFX_BAR()))
        .h(px(size::PRFX_BAR()))
        .w(relative(left))
        .rounded_full()
        .bg(colour)
        .with_animation(
            id,
            Animation::new(span.max(Duration::from_millis(1))),
            move |bar, t| bar.w(relative(left * (1.0 - t))),
        )
        .into_any_element()
}

/// The header icon's colour: muted at rest, yellow for an unsaved file, the state's colour when working, asking or failing.
fn icon_colour(h: &Header, unsaved: bool, theme: &Theme) -> Hsla {
    match h.state.as_ref().map(|s| s.tint) {
        Some(Tint::Work) => theme.status().work,
        Some(Tint::Asks) => theme.status().change,
        Some(Tint::Fail) => theme.status().del,
        _ if unsaved => theme.status().change,
        _ => theme.bar_muted,
    }
}

/// The repository: the branch (never cut), then its counts, tinted capsules when focused.
fn git(g: &GitStatus, focused: bool, theme: &Theme) -> Div {
    let branch = div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::GIT_GAP()))
        .child(
            icons::icon("branch")
                .size(px(size::GIT_ICON()))
                .text_color(theme.bar_muted),
        )
        .child(g.branch.clone());
    let count = |(text, c): (String, Count)| match (focused, c) {
        (true, Count::Add) => tinted(theme, text, theme.status().add),
        (true, Count::Change) => tinted(theme, text, theme.status().change),
        (true, Count::Delete) => tinted(theme, text, theme.status().del),
        _ => div().flex_none().text_color(theme.text_3).child(text),
    };
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(px(size::GIT_GAP()))
        .child(branch)
        .children(g.counts().into_iter().map(count))
}

/// The window's foot: `left` (the host tabs), then `right` (the status corner).
pub fn system(left: Div, right: Div, theme: &Theme) -> Div {
    row(size::BAR_H())
        .text_color(theme.bar_muted)
        .child(left)
        .child(div().flex_1())
        .child(right)
}
