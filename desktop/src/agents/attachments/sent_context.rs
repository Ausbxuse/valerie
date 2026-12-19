//! A sent message's context read back from its text (what `Attachments::take`, and iter-864's
//! composer, wrote after "Context:"): the words alone and one chip per file, quote, command, page
//! or paste, as iter-864 folds them.

/// One chip of a sent message's context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SentChip {
    /// The file's name (`main.rs`, `main.rs:3-9`), the page's title, the command's start or
    /// `Pasted text · 12 lines`.
    pub label: String,
    /// The text a paste or quote carried, a command's output: what the chip opens to.
    pub text: String,
    /// A terminal's command, whole.
    pub command: Option<String>,
}

impl SentChip {
    /// Whether a click shows more of it.
    pub fn opens(&self) -> bool {
        self.command.is_some() || !self.text.is_empty()
    }
}

/// `message` without the wrapper Claude Code puts around pasted text
/// (`<pasted_content id="33e2">` … `</pasted_content id="33e2">`).
fn unwrap_pasted(message: &str) -> &str {
    let inner = || {
        let rest = message.trim().strip_prefix("<pasted_content id=\"")?;
        let (id, body) = rest.split_once("\">")?;
        let end = format!("</pasted_content id=\"{id}\">");
        Some(body.trim_end().strip_suffix(&end)?.trim_matches('\n'))
    };
    inner().unwrap_or(message)
}

/// `message` split into its words and its context chips (none: the message as it is).
pub fn split(message: &str) -> (String, Vec<SentChip>) {
    let message = unwrap_pasted(message);
    let Some(at) = message.find("\n\nContext:\n") else {
        return (message.to_owned(), Vec::new());
    };
    let mut chips: Vec<SentChip> = Vec::new();
    let mut fence: Option<String> = None;
    // Whether the next fenced block is the last chip's text.
    let mut owns = false;
    for l in message[at + 11..].lines() {
        if let Some(f) = &fence {
            if l == f {
                (fence, owns) = (None, false);
            } else if let Some(c) = chips.last_mut().filter(|_| owns) {
                c.text.push_str(l);
                c.text.push('\n');
            }
            continue;
        }
        if l.starts_with("```") {
            fence = Some(l.chars().take_while(|c| *c == '`').collect());
        } else if owns && l.starts_with("Pasted text (") {
            // a quote's own lines (`ga`)
        } else if !l.is_empty() {
            owns = false;
            if let Some((chip, takes)) = chip(l) {
                chips.push(chip);
                owns = takes;
            }
        }
    }
    for c in &mut chips {
        c.text.truncate(c.text.trim_end_matches('\n').len());
    }
    (message[..at].to_owned(), chips)
}

/// The chip line `l` of the context stands for, and whether the fenced block under it is its text.
fn chip(l: &str) -> Option<(SentChip, bool)> {
    let item = l.strip_prefix("- ").unwrap_or(l);
    let label = |label: String| SentChip {
        label,
        ..Default::default()
    };
    let cut = |s: &str, n: usize| s.chars().take(n).collect::<String>();
    if let Some((cmd, _)) = item.strip_prefix("`$ ").and_then(|r| r.rsplit_once('`')) {
        let chip = SentChip {
            command: Some(cmd.to_owned()),
            ..label(format!("$ {}", cut(cmd, 38)))
        };
        return Some((chip, true));
    }
    if let Some(r) = item.strip_prefix("Pasted text (") {
        let n = r.split(' ').next().unwrap_or("");
        let s = if n == "1" { "" } else { "s" };
        // a long one was saved as a file (iter-864), its text not in the message
        let here = !r.contains("saved at `");
        return Some((label(format!("Pasted text · {n} line{s}")), here));
    }
    if let Some(p) = item.strip_prefix('`').and_then(|r| r.strip_suffix('`')) {
        let name = p.rsplit('/').next().unwrap_or(p);
        return Some((label(name.to_owned()), is_quote(p)));
    }
    let page = item.strip_prefix('[').and_then(|r| r.split_once("]("));
    if let Some((title, _)) = page {
        return Some((label(cut(title, 40)), false));
    }
    l.starts_with("- ").then(|| (label(cut(item, 40)), false))
}

/// `path:3-9` or `path:3`: lines quoted from the editor.
fn is_quote(p: &str) -> bool {
    p.rsplit_once(':')
        .is_some_and(|(_, r)| !r.is_empty() && r.chars().all(|c| c.is_ascii_digit() || c == '-'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agents::attachments::model::{Attachments, Item};
    use std::path::PathBuf;

    fn sent(typed: &str, items: Vec<Item>) -> String {
        let mut a = Attachments {
            items,
            ..Default::default()
        };
        a.take(typed).0
    }

    /// (typed, cards, the words shown, the chips' labels and texts)
    type Case = (
        &'static str,
        Vec<Item>,
        &'static str,
        Vec<(&'static str, &'static str)>,
    );

    #[test]
    fn files_pastes_and_quotes_fold_into_chips() {
        let cases: Vec<Case> = vec![
            ("plain", vec![], "plain", vec![]),
            (
                "Fix this",
                vec![Item::File(PathBuf::from("/w/src/main.rs"))],
                "Fix this",
                vec![("main.rs", "")],
            ),
            (
                "",
                vec![Item::Pasted("one\ntwo\n".into())],
                "Please look at this context.",
                vec![("Pasted text · 2 lines", "one\ntwo")],
            ),
            (
                "why",
                vec![
                    Item::Quote("/w/a.rs:3-4".into(), "let a;\nlet b;".into()),
                    Item::File(PathBuf::from("/w/notes.md")),
                    Item::Pasted("has ``` inside".into()),
                ],
                "why",
                vec![
                    ("a.rs:3-4", "let a;\nlet b;"),
                    ("notes.md", ""),
                    ("Pasted text · 1 line", "has ``` inside"),
                ],
            ),
        ];
        for (typed, items, words, want) in cases {
            let (got_words, chips) = split(&sent(typed, items));
            assert_eq!(got_words, words);
            let got: Vec<(&str, &str)> = chips
                .iter()
                .map(|c| (c.label.as_str(), c.text.as_str()))
                .collect();
            assert_eq!(got, want, "{typed}");
        }
    }

    #[test]
    fn iter_864s_commands_pages_and_wrapped_messages_fold_too() {
        let msg = "\n\n<pasted_content id=\"33e2\">\nj\n\nContext:\n\n`$ sudo bash /x/floor.sh --all-the-flags-there-are` (exit 0)\n```text\n> Activating\n\ndone\n```\n`src/a.rs`\n[A page](https://x.org)\n- Pasted text (90 lines) saved at `/c/ab.txt`: read it\n</pasted_content id=\"33e2\">\n";
        let (words, chips) = split(msg);
        assert_eq!(words, "j");
        let labels: Vec<&str> = chips.iter().map(|c| c.label.as_str()).collect();
        let cut = "$ sudo bash /x/floor.sh --all-the-flags-t";
        assert_eq!(labels[0], &cut[..40]);
        assert_eq!(labels[1..], ["a.rs", "A page", "Pasted text · 90 lines"]);
        let whole = "sudo bash /x/floor.sh --all-the-flags-there-are";
        assert_eq!(chips[0].command.as_deref(), Some(whole));
        assert_eq!(chips[0].text, "> Activating\n\ndone");
        assert!(chips[0].opens() && !chips[1].opens() && !chips[3].opens());
        let other = "<pasted_content id=\"a\">x</pasted_content id=\"b\">";
        assert_eq!(split(other).0, other);
    }
}
