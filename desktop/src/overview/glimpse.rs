//! A card's preview lines (iter-864's `preview_lines`): an agent's last words as the bars show
//! them, one line per tool call, the last line strongest; a terminal's last screen lines.

use valerie_proto::{Message, Role};

use crate::picker::chat::clip;

/// How a preview line is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    /// The agent's latest line.
    Last,
    Prose,
    /// A tool call's label, in the mono face.
    Tool,
    /// A terminal's screen line, in the mono face.
    Term,
}

/// The longest preview line kept, in chars.
const WIDE: usize = 160;

/// The agent's last `n` lines, oldest first: each message's last lines, a tool call's label.
pub fn agent(messages: &[Message], n: usize) -> Vec<(Tone, String)> {
    let mut out = Vec::new();
    for m in messages.iter().rev() {
        let tool = match m.role {
            Role::Tool => true,
            Role::User | Role::Assistant => false,
            Role::Turn => continue,
        };
        let lines = m.text.lines().map(str::trim).filter(|l| !l.is_empty());
        if tool {
            out.extend(lines.take(1).map(|l| (Tone::Tool, clip(l, WIDE))));
        } else {
            let lines: Vec<&str> = lines.collect();
            let prose = |l: &&str| (Tone::Prose, clip(l.trim_start_matches(['#', '>']), WIDE));
            out.extend(lines.iter().rev().take(n).map(prose));
        }
        if out.len() >= n {
            break;
        }
    }
    out.truncate(n);
    out.reverse();
    if let Some(last) = out.last_mut().filter(|l| l.0 == Tone::Prose) {
        last.0 = Tone::Last;
    }
    out
}

/// A terminal's screen lines as preview lines.
pub fn term(rows: Vec<String>) -> Vec<(Tone, String)> {
    rows.into_iter().map(|r| (Tone::Term, r)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn last_lines_one_per_tool() {
        let said = Message::said;
        let turn = Message {
            role: Role::Turn,
            ..Message::default()
        };
        let msgs = [
            said(Role::User, "old"),
            said(Role::Assistant, "# Plan\n\n**one**\ntwo"),
            said(Role::Tool, "Read a.rs\nmore"),
            Message::default(),
            said(Role::Assistant, "done `x`"),
            turn,
        ];
        let want = [
            (Tone::Prose, "one"),
            (Tone::Prose, "two"),
            (Tone::Tool, "Read a.rs"),
            (Tone::Last, "done x"),
        ];
        let got = agent(&msgs, 4);
        let got: Vec<(Tone, &str)> = got.iter().map(|(t, s)| (*t, s.as_str())).collect();
        assert_eq!(got, want);
        assert_eq!(agent(&msgs, 1), [(Tone::Last, "done x".to_string())]);
        assert!(agent(&[], 3).is_empty());
    }
}
