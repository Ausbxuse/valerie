//! The 5-hour and weekly limits from `~/.cache/claude-statusline-usage.json`, the file the
//! user's Claude Code status line writes each time it fetches the account's usage
//! (`api.anthropic.com/api/oauth/usage`); re-read when inotify says it was replaced.

use std::path::{Path, PathBuf};

use futures::StreamExt;
use inotify::WatchMask;
use serde_json::Value;
use tokio::sync::watch;
use valerie_proto::status::{Limit, Usage};

pub const FILE: &str = "claude-statusline-usage.json";

/// The limits in the status line's cache (`fetchedAtMs`, `utilization.five_hour`, `.seven_day`).
pub fn parse(json: &str) -> Option<Usage> {
    let value: Value = serde_json::from_str(json).ok()?;
    let at = &value["utilization"];
    let usage = Usage {
        five_hour: limit(&at["five_hour"]),
        week: limit(&at["seven_day"]),
        fetched_at: value["fetchedAtMs"].as_i64().unwrap_or(0) / 1000,
    };
    (usage.five_hour.is_some() || usage.week.is_some()).then_some(usage)
}

fn limit(window: &Value) -> Option<Limit> {
    let used_pct = window["utilization"].as_f64()? as f32;
    let resets_at = window["resets_at"].as_str().and_then(epoch).unwrap_or(0);
    Some(Limit {
        used_pct,
        resets_at,
    })
}

/// RFC 3339 ("2026-12-14T07:30:00.751799+00:00", "…Z") as seconds since the Unix epoch.
pub fn epoch(text: &str) -> Option<i64> {
    let num = |r: std::ops::Range<usize>| text.get(r)?.parse::<i64>().ok();
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, s) = (num(11..13)?, num(14..16)?, num(17..19)?);
    let zone = text[19..].trim_start_matches(|c: char| c == '.' || c.is_ascii_digit());
    let offset = match zone {
        "Z" | "z" => 0,
        z if z.len() == 6 => {
            let sign = if z.starts_with('-') { -1 } else { 1 };
            sign * (z[1..3].parse::<i64>().ok()? * 3600 + z[4..6].parse::<i64>().ok()? * 60)
        }
        _ => return None,
    };
    // Days from civil (Howard Hinnant's algorithm).
    let y = if mo <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((mo + 9) % 12) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    Some(days * 86_400 + h * 3600 + mi * 60 + s - offset)
}

fn read(path: &Path) -> Option<Usage> {
    parse(&std::fs::read_to_string(path).ok()?)
}

/// The limits now and after every rewrite of the cache file in `cache_dir`.
pub fn watch(cache_dir: PathBuf) -> watch::Receiver<Option<Usage>> {
    let path = cache_dir.join(FILE);
    let mask = WatchMask::CLOSE_WRITE | WatchMask::MOVED_TO | WatchMask::CREATE;
    let changes = crate::notify::folder(&cache_dir, mask);
    let (tx, rx) = watch::channel(read(&path));
    if let Some(mut changes) = changes {
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    event = changes.next() => {
                        let ours = event.and_then(Result::ok).is_some_and(|e| {
                            e.name.is_some_and(|n| n == FILE)
                        });
                        if !ours { continue; }
                    }
                    _ = tx.closed() => return,
                }
                let now = read(&path);
                tx.send_if_modified(|was| (*was != now).then(|| *was = now).is_some());
            }
        });
    }
    rx
}

#[cfg(test)]
mod tests {
    use super::{epoch, parse};

    #[test]
    fn times_from_rfc3339() {
        for (text, want) in [
            ("1970-01-01T00:00:00Z", Some(0)),
            ("2026-12-14T07:30:00.751799+00:00", Some(1_797_233_400)),
            ("2026-12-14T08:30:00+01:00", Some(1_797_233_400)),
            ("2026-12-14", None),
        ] {
            assert_eq!(epoch(text), want, "{text}");
        }
    }

    #[test]
    fn the_status_lines_cache() {
        let json = r#"{"fetchedAtMs": 1797220941951, "utilization": {
            "five_hour": {"utilization": 6.0, "resets_at": "2026-12-14T07:30:00.751799+00:00"},
            "seven_day": {"utilization": 32.0, "resets_at": null}, "seven_day_opus": null}}"#;
        let usage = parse(json).unwrap();
        assert_eq!(usage.fetched_at, 1_797_220_941);
        let five = usage.five_hour.unwrap();
        assert_eq!((five.used_pct, five.resets_at), (6.0, 1_797_233_400));
        assert_eq!(usage.week.unwrap().resets_at, 0);
        assert_eq!(parse(r#"{"utilization": {}}"#), None);
        assert_eq!(parse("not json"), None);
    }
}
