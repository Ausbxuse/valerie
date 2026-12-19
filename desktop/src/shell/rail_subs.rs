//! The rail tile's subagents bar (iter-864's `sub_bar`): while a window's agent has subagents
//! running, a bar a pip high under the pips (as wide as their row, at least three pips'), filled
//! by their work (each one's tool calls over a soft cap, their mean) in the working colour; on
//! the inverted tile the other theme's working colour. Its words go in the tile's tooltip: how
//! many, the busiest one's task, for how long.

use gpui::{Div, div, prelude::*, px};
use valerie_proto::status::Subs;

use crate::agents::live::span;
use crate::theme::{Theme, size};

/// The bar, placed in its tile (`pips`: the pip row's count).
pub fn bar(subs: &Subs, pips: usize, current: bool, theme: &Theme) -> Div {
    let (pw, ph, gap) = (size::PIP_W(), size::PIP_H(), size::PIP_GAP());
    let row = |n: usize| n as f32 * pw + n.saturating_sub(1) as f32 * gap;
    let w = row(pips).max(3.0 * pw);
    let row_h = if pips > 0 { ph } else { 0.0 };
    let stack = size::TILE_FONT() + size::MONO_GAP() + row_h;
    let y = (size::TILE() - stack) / 2.0 + stack + size::MONO_GAP();
    let (fill, track) = match current {
        true => (other_work(theme), theme.bar_frame.opacity(0.14)),
        false => (theme.mark_work, theme.bar_fg.opacity(0.14)),
    };
    let done = div()
        .h_full()
        .w(px(w * subs.fraction().clamp(0.0, 1.0)))
        .rounded(px(ph / 2.0))
        .bg(fill);
    div()
        .absolute()
        .left(px((size::TILE() - w) / 2.0))
        .top(px(y))
        .w(px(w))
        .h(px(ph))
        .rounded(px(ph / 2.0))
        .bg(track)
        .overflow_hidden()
        .child(done)
}

/// The other theme's working colour, which reads on the inverted tile's ink.
fn other_work(theme: &Theme) -> gpui::Hsla {
    match theme.dark {
        true => Theme::light().mark_work,
        false => Theme::dark().mark_work,
    }
}

/// "2 subagents · Find the tests · 3m 12s" at `now_ms`.
pub fn words(subs: &Subs, now_ms: u64) -> String {
    let n = subs.tools.len();
    let count = format!("{n} subagent{}", if n == 1 { "" } else { "s" });
    let secs = now_ms.saturating_sub(subs.since_ms) / 1000;
    let mut parts = vec![count];
    parts.extend((!subs.busiest.is_empty()).then(|| subs.busiest.clone()));
    parts.extend((subs.since_ms > 0).then(|| span(secs)));
    parts.join(" · ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tooltip_says_how_many_the_busiest_task_and_how_long() {
        let subs = Subs {
            tools: vec![2, 5],
            busiest: "Find the tests".into(),
            since_ms: 1_000,
        };
        assert_eq!(
            words(&subs, 193_000),
            "2 subagents · Find the tests · 3m 12s"
        );
        let one = Subs {
            tools: vec![0],
            ..Subs::default()
        };
        assert_eq!(words(&one, 5), "1 subagent");
        assert!((subs.fraction() - (2.0 / 12.0 + 5.0 / 15.0) / 2.0).abs() < 1e-6);
    }
}
