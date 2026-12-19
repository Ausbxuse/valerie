//! The recent part of a transcript: enough of the file's end for what a conversation shows. A
//! day's transcript is 100 MB and more and takes seconds to read whole; its end, milliseconds.

use std::path::Path;

use valerie_proto::{Message, Role};

use super::follow::read_from;
use super::transcript::{conversation, Tail};

/// How many messages a conversation opens with.
pub const TAIL: usize = 200;
/// How much of the file's end is read first; four times as much until it is enough.
pub const SPAN: u64 = 1 << 20;

/// The transcript's last messages, at least `TAIL` with the prompt they answer among them (all,
/// when it has fewer), and the tail to go on from. Reads further back, to the whole file, while a
/// prompt answers a line before the part read (a rewind), and until the part read holds the end
/// of the turn before the last: what is queued, and the tokens of a turn at work, are counted from
/// the lines of the last turn, all of them (a long turn writes more than a `SPAN`, and the prompts
/// queued in it vanished).
pub fn read(path: &Path, mut span: u64) -> (Tail, Vec<Message>) {
    let len = std::fs::metadata(path).map_or(0, |m| m.len());
    while span < len {
        let from = len - span;
        let bytes = read_from(path, from);
        let start = bytes
            .iter()
            .position(|&b| b == b'\n')
            .map_or(bytes.len(), |at| at + 1);
        let (mut tail, entries) = Tail::whole(&bytes[start..]);
        let messages = conversation(entries);
        let prompted = messages.iter().any(|m| m.role == Role::User);
        let turn_ended = messages.iter().any(|m| m.role == Role::Turn);
        if prompted && turn_ended && messages.len() >= TAIL && !tail.tree.lost() {
            tail.offset = from + bytes.len() as u64;
            tail.partway = true;
            return (tail, messages);
        }
        span *= 4;
    }
    let (tail, entries) = Tail::whole(&read_from(path, 0));
    (tail, conversation(entries))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(n: usize, parent: Option<usize>) -> String {
        let role = if n.is_multiple_of(2) {
            "user"
        } else {
            "assistant"
        };
        let parent = parent.map_or("null".into(), |p| format!("\"u{p}\""));
        format!(
            "{{\"type\":\"{role}\",\"uuid\":\"u{n}\",\"parentUuid\":{parent},\"message\":{{\"content\":[{{\"type\":\"text\",\"text\":\"said {n}\"}}]}}}}\n"
        )
    }

    /// A turn's end after every tenth line.
    fn end(n: usize) -> String {
        match n % 10 {
            9 => "{\"type\":\"system\",\"subtype\":\"turn_duration\",\"durationMs\":1000}\n".into(),
            _ => String::new(),
        }
    }

    #[test]
    fn the_end_is_read_as_the_whole_would_show_it_and_followed_on() {
        let path =
            std::env::temp_dir().join(format!("valerie-recent-{}.jsonl", std::process::id()));
        let mut file: String = (0..1000)
            .map(|n| line(n, n.checked_sub(1)) + &end(n))
            .collect();
        std::fs::write(&path, &file).unwrap();
        let (_, all) = read(&path, u64::MAX);
        let (mut tail, some) = read(&path, 4096);
        assert!(
            some.len() >= TAIL && some.len() < all.len(),
            "{}",
            some.len()
        );
        let said = |m: &&Message| m.role != Role::Turn;
        let tail_of = |ms: &[Message]| {
            ms.iter()
                .filter(said)
                .map(|m| m.text.clone())
                .collect::<Vec<_>>()
        };
        let all_said = tail_of(&all);
        assert_eq!(
            tail_of(&some),
            all_said[all_said.len() - tail_of(&some).len()..]
        );
        assert_eq!(tail.offset, file.len() as u64);
        tail.feed(line(1000, Some(999)).as_bytes());
        assert!(!tail.forked(), "the next prompt");
        // a rewind to before the part read: noticed, and then read from the whole file
        tail.feed(line(1002, Some(1)).as_bytes());
        assert!(tail.forked());
        file += &line(1002, Some(1));
        file += &line(1003, Some(1002));
        std::fs::write(&path, &file).unwrap();
        let (_, rewound) = read(&path, 4096);
        let rewound: Vec<&str> = rewound
            .iter()
            .filter(said)
            .map(|m| m.text.as_str())
            .collect();
        assert_eq!(rewound, ["said 0", "said 1", "said 1002", "said 1003"]);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn a_prompt_queued_early_in_a_long_turn_is_still_queued() {
        let path = std::env::temp_dir().join(format!("valerie-queue-{}.jsonl", std::process::id()));
        let queued =
            "{\"type\":\"queue-operation\",\"operation\":\"enqueue\",\"content\":\"later\"}\n";
        let mut file = line(0, None) + &end(9) + &line(2, Some(0)) + queued;
        file += &(3..2000)
            .map(|n| line(n | 1, Some(n - 1)))
            .collect::<String>();
        std::fs::write(&path, &file).unwrap();
        let (tail, _) = read(&path, 4096);
        assert_eq!(tail.queued(), ["later"], "read back to the turn's start");
        let _ = std::fs::remove_file(&path);
    }
}
