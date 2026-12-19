//! The agent header's subagents meter (iter-864's subB): in a plain capsule before the state's,
//! one ring filled by their work in the working colour, how many run ("3 agents"), the busiest
//! one's task and how long they have run ("· 4m"); the shell redrawn as the meters change.

use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{Context, Div, Entity, FontWeight, canvas, div, prelude::*, px};
use valerie_proto::status::Subs;

use super::view::Shell;
use crate::agents::live::short;
use crate::status::Status;
use crate::status::ring::arc;
use crate::theme::{Theme, size};

/// The shell is drawn again when an agent's subagents change: the rail and the bar follow the
/// readings themselves (parts.rs), and the headers' meters are all the shell draws of them, so a
/// second's reading redraws no column.
pub(super) fn follow(status: &Entity<Status>, cx: &mut Context<Shell>) {
    let mut subs = Vec::new();
    cx.observe(status, move |_, status, cx| {
        let report = &status.read(cx).report;
        let now: Vec<_> = report.meters.iter().map(|m| m.subs.clone()).collect();
        if std::mem::replace(&mut subs, now) != subs {
            cx.notify();
        }
    })
    .detach();
}

/// The meter's capsule, the clock read now.
pub fn meter(subs: &Subs, theme: &Theme) -> Div {
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    let (count, task, since) = words(subs, now_ms);
    let faint = |s: String| div().flex_none().text_color(theme.text_3).child(s);
    let task = task.map(|t| {
        let cut = div().max_w(px(size::SUBS_TASK_W())).truncate();
        [faint("·".into()), cut.text_color(theme.text_2).child(t)]
    });
    div()
        .flex_none()
        .flex()
        .items_center()
        .gap(px(size::SUBS_GAP()))
        .h(px(size::CAPSULE_H()))
        .px(px(size::CAPSULE_PAD()))
        .rounded(px(size::CAPSULE_RADIUS()))
        .text_size(px(size::CAPSULE_TEXT()))
        .bg(theme.capsule)
        .child(ring(subs.fraction(), theme))
        .child(
            div()
                .flex_none()
                .text_color(theme.text)
                .font_weight(FontWeight::MEDIUM)
                .child(count),
        )
        .children(task.into_iter().flatten())
        .children(since.map(|s| faint(format!("· {s}"))))
}

/// The ring: a track in the hairline's colour, `frac` of it from the top in the working colour.
fn ring(frac: f32, theme: &Theme) -> Div {
    let (fill, track) = (theme.status().work, theme.edge);
    let paint = move |b: gpui::Bounds<gpui::Pixels>, w: &mut gpui::Window| {
        let r = f32::from(b.size.width) * 5.0 / 13.0;
        arc(w, b.center(), r, size::SUBS_RING_W(), 1.0, track, false);
        if frac > 0.0 {
            arc(
                w,
                b.center(),
                r,
                size::SUBS_RING_W(),
                frac.min(1.0),
                fill,
                false,
            );
        }
    };
    let d = size::SUBS_RING();
    div()
        .flex_none()
        .size(px(d))
        .child(canvas(|_, _, _| {}, move |b, _, w, _| paint(b, w)).size_full())
}

/// "3 agents", the busiest one's task, how long the first has run at `now_ms`.
fn words(subs: &Subs, now_ms: u64) -> (String, Option<String>, Option<String>) {
    let n = subs.tools.len();
    let count = format!("{n} agent{}", if n == 1 { "" } else { "s" });
    let task = Some(subs.busiest.trim().to_string()).filter(|t| !t.is_empty());
    let secs = now_ms.saturating_sub(subs.since_ms) / 1000;
    (count, task, (subs.since_ms > 0).then(|| short(secs)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_many_the_busiest_task_and_how_long() {
        let subs = Subs {
            tools: vec![2, 5, 0],
            busiest: "Find the tests".into(),
            since_ms: 1_000,
        };
        let (count, task, since) = words(&subs, 241_000);
        assert_eq!(count, "3 agents");
        assert_eq!(task.as_deref(), Some("Find the tests"));
        assert_eq!(since.as_deref(), Some("4m"));
        let one = Subs {
            tools: vec![0],
            ..Subs::default()
        };
        assert_eq!(words(&one, 5), ("1 agent".into(), None, None));
    }
}
