//! An agent's last few messages for its list entry: its transcript's tail read once per list
//! change (no follow, no polling), tool calls as their labels, long text cut.

use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use valerie_proto::{Message, Role};

use super::list::Session;
use super::transcript::{conversation, Tail};

/// How many messages an entry carries.
const KEEP: usize = 6;
/// How much of the transcript's end is read.
const TAIL: u64 = 256 * 1024;
/// The longest text kept per message, in chars.
const WIDE: usize = 600;

/// `session`'s last messages, oldest first; none when its transcript can't be read.
pub fn last(projects: &Path, session: &Session) -> Vec<Message> {
    let path = super::follow::transcript(projects, session);
    let bytes = tail(&path).unwrap_or_default();
    pick(&bytes)
}

/// The file's last `TAIL` bytes from the first whole line on.
fn tail(path: &Path) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    let from = len.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    if from > 0 {
        let start = bytes
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |i| i + 1);
        bytes.drain(..start);
    }
    Some(bytes)
}

/// The last messages of these transcript lines, cut down to what a card shows.
fn pick(bytes: &[u8]) -> Vec<Message> {
    let (_, entries) = Tail::whole(bytes);
    card(conversation(entries))
}

/// The last of these messages, cut down to what a card shows (any agent's: Codex's too).
pub fn card(messages: Vec<Message>) -> Vec<Message> {
    let shown = messages.into_iter().filter(|m| m.role != Role::Turn);
    let mut out: Vec<Message> = shown
        .rev()
        .take(KEEP)
        .map(|m| Message::said(m.role, m.text.chars().take(WIDE).collect::<String>()))
        .collect();
    out.reverse();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_messages_cut_and_in_order() {
        let line = |role: &str, text: &str, n: usize| {
            let v = serde_json::json!({
                "type": role,
                "uuid": format!("u{n}"),
                "parentUuid": (n > 0).then(|| format!("u{}", n - 1)),
                "message": { "role": role, "content": text },
            });
            format!("{v}\n")
        };
        let long = "x".repeat(WIDE + 50);
        let mut bytes = String::new();
        for i in 0..KEEP + 2 {
            bytes += &line("user", &format!("ask {i}"), i);
        }
        bytes += &line("assistant", &long, KEEP + 2);
        let got = pick(bytes.as_bytes());
        assert_eq!(got.len(), KEEP);
        assert_eq!(got[0].text, "ask 3");
        assert_eq!(got[KEEP - 1].role, Role::Assistant);
        assert_eq!(got[KEEP - 1].text.chars().count(), WIDE);
        assert!(pick(b"").is_empty());
    }
}
