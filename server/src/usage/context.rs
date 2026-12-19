//! An agent's context fill from its transcript: the newest assistant message's usage (its input
//! plus cache reads and writes, what the model saw), and the window its model has.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;

/// How much of the transcript's end is read: the newest model call is near it.
const TAIL: u64 = 256 * 1024;

/// Tokens in context and the window, from the newest usage in these transcript lines.
pub fn fill(text: &str) -> Option<(u64, u64)> {
    text.lines().rev().find_map(|line| {
        if !line.contains("\"usage\"") {
            return None;
        }
        let value: Value = serde_json::from_str(line).ok()?;
        let message = &value["message"];
        let usage = &message["usage"];
        let tokens = [
            "input_tokens",
            "cache_read_input_tokens",
            "cache_creation_input_tokens",
        ]
        .iter()
        .map(|k| usage[*k].as_u64().unwrap_or(0))
        .sum::<u64>();
        (tokens > 0).then(|| {
            (
                tokens,
                window(message["model"].as_str().unwrap_or(""), tokens),
            )
        })
    })
}

/// 1M when the model's id says so ("[1m]") or the context is past 200k, else 200k.
fn window(model: &str, tokens: u64) -> u64 {
    let one_m = model
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|w| w.eq_ignore_ascii_case("1m"));
    if one_m || tokens > 200_000 {
        1_000_000
    } else {
        200_000
    }
}

/// The fill of the transcript at `path`; `None` when it has no usage yet.
pub fn read(path: &Path) -> Option<(u64, u64)> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    fill(&String::from_utf8_lossy(&bytes))
}

#[cfg(test)]
mod tests {
    use super::fill;

    #[test]
    fn the_newest_usage_counts() {
        let old = r#"{"type":"assistant","message":{"model":"claude-opus-4-5","usage":{"input_tokens":5,"cache_read_input_tokens":1000}}}"#;
        let new = r#"{"type":"assistant","message":{"model":"claude-opus-4-5","usage":{"input_tokens":2,"cache_read_input_tokens":120000,"cache_creation_input_tokens":3000,"output_tokens":9}}}"#;
        let user = r#"{"type":"user","message":{"content":"hi"}}"#;
        let text = [old, new, user, "{\"usage\" broken"].join("\n");
        assert_eq!(fill(&text), Some((123_002, 200_000)));
        assert_eq!(fill(user), None);
        let big = r#"{"message":{"model":"x","usage":{"input_tokens":300000}}}"#;
        assert_eq!(fill(big), Some((300_000, 1_000_000)));
        let one_m = r#"{"message":{"model":"claude-opus-4-5[1m]","usage":{"input_tokens":1}}}"#;
        assert_eq!(fill(one_m), Some((1, 1_000_000)));
    }
}
