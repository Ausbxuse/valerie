//! "It's asking": the question the agent waits on, as iter-864 draws it: an amber label with
//! the ask icon, the bold title, the command in mono, the details as grey lines, the choices
//! as outlined numbered rows (the one Enter takes ringed in the accent; a question taking
//! several shows boxes and a Submit row). No card around it.

use gpui::{
    AnyElement, FontWeight, InteractiveElement, IntoElement, ParentElement, SharedString,
    StatefulInteractiveElement, Styled, div, prelude::FluentBuilder, px,
};
use std::time::{Duration, SystemTime};
use valerie_proto::agents::SUBMIT;

use valerie_proto::{Ask, Choice};

use super::rows::OnKey;
use crate::fonts::{MONO, SANS};
use crate::icons::icon;
use crate::theme::Theme;
use crate::theme::size::{ASK_MARK_W, ASK_ROW_RADIUS, SMALL, STEP_FONT, STEP_LINE, cp};

/// The question in iter-864's order: a question taking several shows its Submit row last,
/// under "Chat about this" (the pane draws it above; answers go by key, so the pane's own
/// order still drives the arrows); `selected` follows it.
pub fn shown(mut ask: Ask) -> Ask {
    if let Some(i) = ask.choices.iter().position(|c| c.key == SUBMIT) {
        let submit = ask.choices.remove(i);
        ask.choices.push(submit);
        ask.selected = match ask.selected {
            s if s == i => ask.choices.len() - 1,
            s if s > i => s - 1,
            s => s,
        };
    }
    ask
}

/// The time `since_ms` (epoch ms; 0 unknown) as a `SystemTime`.
fn at(since_ms: u64) -> Option<SystemTime> {
    (since_ms > 0).then(|| SystemTime::UNIX_EPOCH + Duration::from_millis(since_ms))
}

/// How long it has asked (since `since_ms`), in whole minutes as iter-864's phone wrote it
/// ("12 min", "2h 10m", "3d"); empty under a minute or unknown.
pub fn waited(since_ms: u64, now: SystemTime) -> String {
    let secs = at(since_ms)
        .and_then(|t| now.duration_since(t).ok())
        .map_or(0, |d| d.as_secs());
    match secs / 60 {
        0 => String::new(),
        m if m < 60 => format!("{m} min"),
        m if m < 24 * 60 => format!("{}h {}m", m / 60, m % 60),
        m => format!("{}d", m / (24 * 60)),
    }
}

/// When the age next changes: at the next whole minute of the wait (none when unknown).
pub fn next_minute(since_ms: u64, now: SystemTime) -> Option<Duration> {
    let into = now
        .duration_since(at(since_ms)?)
        .unwrap_or_default()
        .as_secs()
        % 60;
    Some(Duration::from_secs(60 - into))
}

/// The block; `at` is the marked choice, `age` how long it has asked, `on_answer` gets a
/// clicked choice's key.
pub fn block(ask: &Ask, (at, age): (usize, &str), t: &Theme, on_answer: OnKey) -> AnyElement {
    let label = label(age, t);
    let command = (!ask.command.is_empty()).then(|| {
        div()
            .mt(px(cp(2.0)))
            .font_family(MONO)
            .text_color(t.text_2)
            .children(ask.command.lines().map(|l| div().child(l.to_string())))
    });
    let details = ask
        .detail
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| div().mt(px(cp(2.0))).text_color(t.text_2).child(l.clone()));
    let choices = ask.choices.iter().enumerate().map(|(i, c)| {
        let answer = on_answer.clone();
        let key = c.key.clone();
        row(c, i == at, t).on_click(move |_, window, cx| answer(&key, window, cx))
    });
    div()
        .flex()
        .flex_col()
        .font_family(SANS)
        .text_size(px(STEP_FONT()))
        .line_height(px(STEP_LINE()))
        .child(label)
        .child(
            div()
                .mt(px(cp(6.0)))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text)
                .child(ask.title.clone()),
        )
        .children(command)
        .children(details)
        .child(
            div()
                .mt(px(cp(12.0)))
                .flex()
                .flex_col()
                .gap(px(cp(6.0)))
                .children(choices),
        )
        .into_any_element()
}

/// The block's first line: the ask icon and "It's asking" in amber, how long it has asked at the
/// right.
fn label(age: &str, t: &Theme) -> gpui::Div {
    div()
        .flex()
        .items_center()
        .gap(px(cp(6.0)))
        .text_size(px(SMALL().0))
        .line_height(px(SMALL().1))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.yellow)
        .child(
            icon("ask")
                .size(px(SMALL().1 * 0.8))
                .flex_none()
                .text_color(t.yellow),
        )
        .child("It's asking")
        .child(div().flex_1())
        .child(
            div()
                .flex_none()
                .font_weight(FontWeight::NORMAL)
                .text_color(t.text_3)
                .child(age.to_owned()),
        )
}

/// A choice's mark: its number, a box where several may be ticked (ticked: the accent's tick),
/// "↵" for the Submit row under them.
fn mark(c: &Choice, t: &Theme) -> AnyElement {
    match c.checked {
        Some(true) => icon("tick")
            .size(px(ASK_MARK_W()))
            .text_color(t.accent)
            .into_any_element(),
        Some(false) => div()
            .mt(px(cp(4.0)))
            .size(px(cp(12.0)))
            .border_1()
            .border_color(t.text_3)
            .rounded(px(cp(3.0)))
            .into_any_element(),
        None if c.key == SUBMIT => "↵".into_any_element(),
        None => c.key.clone().into_any_element(),
    }
}

/// A choice: its mark, then its words; `on` is the one Enter takes, ringed like a ticked box.
fn row(c: &Choice, on: bool, t: &Theme) -> gpui::Stateful<gpui::Div> {
    let ticked = c.checked == Some(true);
    let ring = if on || ticked {
        t.accent.opacity(0.55)
    } else {
        t.line
    };
    let hover = t.hover;
    div()
        .id(SharedString::from(format!("choice-{}", c.key)))
        .flex()
        .items_start()
        .gap(px(cp(10.0)))
        .px(px(cp(12.0)))
        .py(px(cp(8.0)))
        .rounded(px(ASK_ROW_RADIUS()))
        .border_1()
        .border_color(ring)
        .when(on, |d| d.bg(t.text.opacity(0.05)))
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .child(
            div()
                .flex_none()
                .w(px(ASK_MARK_W()))
                .text_color(t.text_2)
                .child(mark(c, t)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(t.text)
                .child(c.label.clone()),
        )
}

/// The question as shown: the free-text choice being answered says where the words go.
pub fn typing(ask: &Ask, key: Option<&str>) -> Ask {
    let mut ask = ask.clone();
    for c in ask
        .choices
        .iter_mut()
        .filter(|c| Some(c.key.as_str()) == key)
    {
        c.label = "Type your answer below; Enter sends it".into();
    }
    ask
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choice(key: &str) -> Choice {
        Choice {
            key: key.into(),
            label: key.into(),
            ..Choice::default()
        }
    }

    #[test]
    fn submit_shows_last_and_the_marked_choice_follows() {
        let pane = |selected| Ask {
            choices: ["1", "2", SUBMIT, "4"].map(choice).to_vec(),
            selected,
            ..Ask::default()
        };
        let keys = |a: &Ask| a.choices.iter().map(|c| c.key.clone()).collect::<Vec<_>>();
        assert_eq!(keys(&shown(pane(0))), ["1", "2", "4", SUBMIT]);
        for (on, shown_at) in [(0, 0), (2, 3), (3, 2)] {
            assert_eq!(shown(pane(on)).selected, shown_at, "pane's {on}");
        }
    }

    #[test]
    fn the_age_in_whole_minutes() {
        let since = 1_000_000;
        let t = SystemTime::UNIX_EPOCH + Duration::from_millis(since);
        let after = |s| t + Duration::from_secs(s);
        let cases = [
            (30, ""),
            (61, "1 min"),
            (3600 * 2 + 600, "2h 10m"),
            (86_400 * 3, "3d"),
        ];
        for (secs, want) in cases {
            assert_eq!(waited(since, after(secs)), want);
        }
        assert_eq!(next_minute(since, after(61)), Some(Duration::from_secs(59)));
        assert_eq!(
            (waited(0, after(600)), next_minute(0, t)),
            (String::new(), None)
        );
    }
}
