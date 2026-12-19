//! The thread's time lines in words: the live "Working · 3m · 4.2k tok" while a turn runs,
//! "Thought for 12s" over a reply, "3m 12s · 4.2k tok" where a turn ended; and their quiet line.
//! What still runs beside the turn ("2 agents", "1 shell running") is counted here too.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui::{AnyElement, IntoElement, ParentElement, Styled, div, px};
use valerie_proto::agents::{Message, Tool, ToolState};
use valerie_proto::{Turn, Working};

use crate::fonts::SANS;
use crate::theme::Theme;
use crate::theme::size::{STEP_FONT, STEP_H, STEP_LINE};

/// A token count, short: "740", "4.2k", "38k", "1.2M".
pub fn tokens(t: u64) -> String {
    match t {
        0..250 => t.to_string(),
        250..1000 => (t / 10 * 10).to_string(),
        1000..10_000 => format!("{:.1}k", (t as f64 / 100.0).round() / 10.0),
        10_000..1_000_000 => format!("{}k", (t as f64 / 1000.0).round() as u64),
        _ => format!("{:.1}M", (t as f64 / 100_000.0).round() / 10.0),
    }
}

/// "12s", "3m 12s", "1h 4m".
pub fn span(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m {}s", secs / 60, secs % 60),
        _ => format!("{}h {}m", secs / 3600, secs % 3600 / 60),
    }
}

/// "Working", then "· 3m" from 30 s on (whole minutes, so it changes once a minute) and
/// "· 4.2k tok" above 250 tokens.
pub fn working(secs: u64, toks: u64) -> String {
    let mut line = String::from("Working");
    if secs >= 30 {
        line.push_str(&format!(" · {}", worked_for(secs)));
    }
    if toks > 250 {
        line.push_str(&format!(" · {} tok", tokens(toks)));
    }
    line
}

/// How long a turn has run, in whole minutes: "<1m", "3m", "1h 4m" (the header's working word).
pub fn worked_for(secs: u64) -> String {
    match secs {
        0..60 => "<1m".into(),
        60..3600 => format!("{}m", secs / 60),
        _ => format!("{}h {}m", secs / 3600, secs % 3600 / 60),
    }
}

/// How long subagents have run, short (iter-864's `sub_elapsed`): "40s", "4m", "1h05".
pub fn short(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs}s"),
        60..3600 => format!("{}m", secs / 60),
        _ => format!("{}h{:02}", secs / 3600, secs % 3600 / 60),
    }
}

/// How long the turn has run, by the clock now.
pub fn elapsed(w: &Working, now: SystemTime) -> u64 {
    let now_ms = now
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64;
    now_ms.saturating_sub(w.since_ms) / 1000
}

/// When the live line next changes its words: at 30 s, then at each whole minute.
pub fn next_change(secs: u64) -> Duration {
    let at = if secs < 30 { 30 } else { (secs / 60 + 1) * 60 };
    Duration::from_secs(at - secs)
}

/// The calls still running in the background, in the conversation's order.
#[derive(Debug, Default, PartialEq)]
pub struct Running<'a> {
    /// Subagents (Task/Agent calls) still at work.
    pub agents: usize,
    /// Background shells (Bash `run_in_background`) not yet ended.
    pub shells: Vec<&'a Message>,
}

impl Running<'_> {
    pub fn of(messages: &[Message]) -> Running<'_> {
        let mut out = Running::default();
        for m in messages {
            match &m.tool {
                Some(t) if t.subagent.as_ref().is_some_and(|s| s.running) => out.agents += 1,
                Some(t) if shell(t) => out.shells.push(m),
                _ => {}
            }
        }
        out
    }

    /// "2 agents"; empty when none runs.
    pub fn agents(&self) -> String {
        match self.agents {
            0 => String::new(),
            1 => "1 agent".into(),
            n => format!("{n} agents"),
        }
    }

    /// "1 shell running", "2 shells running".
    pub fn shells(&self) -> String {
        let n = self.shells.len();
        format!("{n} shell{} running", if n == 1 { "" } else { "s" })
    }
}

fn shell(t: &Tool) -> bool {
    t.background && t.state == ToolState::Running
}

/// A turn's "Thought for 12s" (iter-864 thought_text: none under a second; whole seconds,
/// rounded).
pub fn thought(ms: u64) -> Option<String> {
    (ms >= 1000).then(|| format!("Thought for {}", took(ms)))
}

/// A length of time in whole seconds, rounded, as iter-864's turn_time: "5s", "3m 12s".
pub fn took(ms: u64) -> String {
    span((ms + 500) / 1000)
}

/// Where a turn ended, as iter-864's reply foot, with when it ended: "3m 12s · 4.2k tok · 21:33"
/// (its tokens when counted; "Dec 14 21:33" on an earlier day).
pub fn worked(turn: &Turn) -> String {
    let mut parts = vec![span(turn.ms / 1000)];
    if turn.tokens > 0 {
        parts.push(format!("{} tok", tokens(turn.tokens)));
    }
    parts.extend(ended(turn.end_ms, chrono::Local::now()));
    parts.join(" · ")
}

/// When a turn ended `end_ms` after the epoch, in local time: "21:33" today, else "Dec 14 21:33".
fn ended(end_ms: u64, now: chrono::DateTime<chrono::Local>) -> Option<String> {
    use chrono::TimeZone;
    let ms = i64::try_from(end_ms).ok().filter(|ms| *ms > 0)?;
    let at = chrono::Local.timestamp_millis_opt(ms).single()?;
    let day = if at.date_naive() == now.date_naive() {
        ""
    } else {
        "%b %-d "
    };
    Some(at.format(&format!("{day}%H:%M")).to_string())
}

/// A quiet line of words on a step's row: "Thought for 12s", "Working · 3m".
pub fn line(words: &str, theme: &Theme) -> AnyElement {
    quiet(words.to_string(), theme)
}

/// A step row's quiet line holding `words` (plain, or the live line's shimmering ones).
pub fn quiet(words: impl IntoElement, theme: &Theme) -> AnyElement {
    div()
        .flex()
        .items_center()
        .h(px(STEP_H()))
        .font_family(SANS)
        .text_size(px(STEP_FONT()))
        .line_height(px(STEP_LINE()))
        .text_color(theme.thought)
        .child(words)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_for_time_and_tokens() {
        assert_eq!(working(12, 100), "Working");
        assert_eq!(working(45, 251), "Working · <1m · 250 tok");
        assert_eq!(working(185, 980), "Working · 3m · 980 tok");
        assert_eq!(working(3720, 12_400), "Working · 1h 2m · 12k tok");
        let header = [5, 185, 3720].map(worked_for);
        assert_eq!(header, ["<1m", "3m", "1h 2m"], "the header's working word");
        assert_eq!([40, 240, 3900].map(short), ["40s", "4m", "1h05"]);
        assert_eq!(tokens(4_240), "4.2k");
        assert_eq!(tokens(2_000_000), "2.0M");
        assert_eq!(thought(12_400).as_deref(), Some("Thought for 12s"));
        assert_eq!(thought(12_600).as_deref(), Some("Thought for 13s"));
        assert_eq!(thought(200), None);
        let turn = Turn {
            ms: 192_000,
            tokens: 0,
            end_ms: 0,
        };
        assert_eq!(worked(&turn), "3m 12s");
        use chrono::TimeZone;
        let now = chrono::Local
            .with_ymd_and_hms(2026, 12, 15, 22, 0, 0)
            .unwrap();
        let at = |h, m| {
            chrono::Local
                .with_ymd_and_hms(2026, 12, 15, h, m, 0)
                .unwrap()
        };
        let ms = |t: chrono::DateTime<chrono::Local>| t.timestamp_millis() as u64;
        assert_eq!(ended(ms(at(21, 33)), now).as_deref(), Some("21:33"));
        let before = ms(at(21, 33)) - 86_400_000;
        assert_eq!(ended(before, now).as_deref(), Some("Dec 14 21:33"));
        assert_eq!(ended(0, now), None);
        assert_eq!(
            worked(&Turn {
                ms: 13_000,
                tokens: 450,
                end_ms: 0,
            }),
            "13s · 450 tok"
        );
    }

    #[test]
    fn counts_what_still_runs() {
        use ToolState::{Done, Running as On};
        use valerie_proto::agents::{Role, Subagent};
        let call = |background, state, subagent: Option<bool>| Message {
            role: Role::Tool,
            tool: Some(Tool {
                background,
                state,
                subagent: subagent.map(|running| Subagent {
                    running,
                    ..Subagent::default()
                }),
                ..Tool::default()
            }),
            ..Message::default()
        };
        let all = [
            call(false, On, Some(true)),
            call(false, Done, Some(true)),
            call(false, Done, Some(false)),
            call(true, On, None),
            call(true, Done, None),
            call(false, On, None),
        ];
        let running = Running::of(&all);
        assert_eq!(
            (running.agents(), running.shells()),
            ("2 agents".into(), "1 shell running".into())
        );
        assert_eq!(Running::of(&all[2..3]).agents(), "");
        assert_eq!(Running::of(&all[..1]).agents(), "1 agent");
        assert_eq!(
            Running::of(&[all[3].clone(), all[3].clone()]).shells(),
            "2 shells running"
        );
    }

    #[test]
    fn the_live_line_wakes_only_when_its_words_change() {
        assert_eq!(next_change(0), Duration::from_secs(30));
        assert_eq!(next_change(45), Duration::from_secs(15));
        assert_eq!(next_change(60), Duration::from_secs(60));
        assert_eq!(next_change(185), Duration::from_secs(55));
    }
}
