//! A past session's preview as iter-864's history picker showed it: its first turn, a count of
//! the messages left out, its last turns, and a foot naming the host and the message count.

use valerie_proto::Role;
use valerie_proto::past::{Past, Preview};

/// One line of the preview: the user's (in a bubble) or the agent's (plain), clipped.
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub user: bool,
    pub text: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Chat {
    /// Its first turn (the prompt, and the reply's start when the preview reaches it).
    pub head: Vec<Line>,
    /// Its last turns, oldest first.
    pub tail: Vec<Line>,
    /// Messages between the two, not shown.
    pub skipped: usize,
    /// `hub1 · 42 messages`.
    pub foot: String,
}

const USER_CHARS: usize = 280;
const AGENT_CHARS: usize = 700;
/// Lines the end shows at most (from the last user turn among them).
const TAIL: usize = 4;

impl Chat {
    /// `p`'s preview from its last messages (oldest first).
    pub fn new(p: &Past, preview: &Preview) -> Chat {
        let said: Vec<Line> = preview.messages.iter().map(line).collect();
        let total = (p.messages as usize).max(said.len());
        let mut head = Vec::new();
        let mut rest: &[Line] = &said;
        if said.len() >= total {
            let n = said
                .iter()
                .position(|l| !l.user)
                .map_or(said.len(), |i| i + 1);
            let n = n.min(2);
            head = said[..n].to_vec();
            rest = &said[n..];
        } else if !p.prompt.is_empty()
            && said
                .first()
                .is_none_or(|l| !l.user || l.text != clip(&p.prompt, USER_CHARS))
        {
            head.push(Line {
                user: true,
                text: clip(&p.prompt, USER_CHARS),
            });
        }
        let start = rest.len().saturating_sub(TAIL);
        let from = rest[start..]
            .iter()
            .position(|l| l.user)
            .map_or(start, |i| start + i);
        let tail = rest[from..].to_vec();
        let skipped = total.saturating_sub(head.len() + tail.len());
        let foot = match p.host.is_empty() {
            true => format!("{total} messages"),
            false => format!("{} · {total} messages", p.host),
        };
        Chat {
            head,
            tail,
            skipped,
            foot,
        }
    }
}

fn line(m: &valerie_proto::Message) -> Line {
    let user = m.role == Role::User;
    let n = if user { USER_CHARS } else { AGENT_CHARS };
    Line {
        user,
        text: clip(&m.text, n),
    }
}

/// `text` as one paragraph of at most `n` chars, without Markdown's emphasis and code marks.
pub fn clip(text: &str, n: usize) -> String {
    let plain = text.replace("**", "").replace("__", "").replace('`', "");
    let flat: String = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= n {
        return flat;
    }
    let cut: String = flat.chars().take(n).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;
    use valerie_proto::Message;

    fn m(user: bool, text: &str) -> Message {
        let role = if user { Role::User } else { Role::Assistant };
        Message {
            role,
            text: text.into(),
            ..Message::default()
        }
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn a_short_session_shows_its_start_and_its_end() {
        let said = vec![
            m(true, "Why does idle still request frames?"),
            m(false, "It crept toward **100.0**."),
            m(true, "Snap it"),
            m(false, "Done."),
        ];
        let p = Past {
            prompt: "Why does idle still request frames?".into(),
            messages: 4,
            host: "hub1".into(),
            ..Past::default()
        };
        let c = Chat::new(&p, &Preview { messages: said });
        assert_eq!(
            texts(&c.head),
            [
                "Why does idle still request frames?",
                "It crept toward 100.0."
            ]
        );
        assert_eq!(texts(&c.tail), ["Snap it", "Done."]);
        assert_eq!((c.skipped, c.foot.as_str()), (0, "hub1 · 4 messages"));
    }

    #[test]
    fn a_long_session_shows_its_prompt_a_gap_and_its_last_turn() {
        let mut said: Vec<Message> = (0..24).map(|i| m(i % 2 == 0, &format!("m{i}"))).collect();
        said.push(m(false, &"x".repeat(900)));
        let p = Past {
            prompt: "Start".into(),
            messages: 120,
            ..Past::default()
        };
        let c = Chat::new(&p, &Preview { messages: said });
        assert_eq!(texts(&c.head), ["Start"]);
        assert_eq!(&texts(&c.tail)[..2], ["m22", "m23"]);
        assert_eq!(c.tail[2].text.chars().count(), AGENT_CHARS + 1);
        assert_eq!((c.skipped, c.foot.as_str()), (116, "120 messages"));
    }
}
