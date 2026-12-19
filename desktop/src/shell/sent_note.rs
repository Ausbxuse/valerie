//! Where a `ga` card went, as iter-864's sent-context chip: "→ demo-busy › spring.rs:20-22"
//! (and "· 3 chips" with more on the composer) in the system bar for 2.5 s, from the editor, the
//! browser or a PDF alike; and any other short note there (what went to the phone).

use std::time::Duration;

use gpui::{AnyElement, App, Context, FontWeight, Global, div, prelude::*, px};

use super::super::view::Shell;
use crate::fonts;
use crate::theme::{Theme, size as sz};

/// How long the note stays (iter-864's flash_note).
const SHOWN: Duration = Duration::from_millis(2500);

/// The note shown now, and which one it is (a newer one outlives an older one's timer).
#[derive(Default)]
struct SentNote(Option<String>, u64);

impl Global for SentNote {}

/// The note's words: the agent, the card's name (its file's name and lines), the cards waiting.
pub fn words(agent: &str, at: &str, cards: usize) -> String {
    // a file's card by its name; a command's (`$ make test`) whole
    let file = at.rsplit('/').next().filter(|_| !at.starts_with("$ "));
    let name = file.unwrap_or(at);
    let more = if cards > 1 {
        format!(" · {cards} chips")
    } else {
        String::new()
    };
    format!("→ {agent} \u{203a} {name}{more}")
}

impl Shell {
    /// A card went on the window's agent's composer: the bar says where for a moment.
    pub(in crate::shell) fn sent_note(&mut self, at: &str, cx: &mut Context<Self>) {
        let agent = self.shown_agent(cx).map(|a| a.name.clone());
        let agent = agent.unwrap_or_else(|| "agent".into());
        let composer = self.agents.read(cx).composer.clone();
        let cards = composer.read(cx).attached.items.len();
        self.note(words(&agent, at, cards), cx);
    }

    /// `words` in the system bar for a moment ("→ phone › fig.pdf": the head in the accent).
    pub(in crate::shell) fn note(&mut self, words: String, cx: &mut Context<Self>) {
        let note = cx.default_global::<SentNote>();
        note.1 += 1;
        let n = note.1;
        note.0 = Some(words);
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SHOWN).await;
            let _ = this.update(cx, |_, cx| {
                let note = cx.default_global::<SentNote>();
                if note.1 == n {
                    note.0 = None;
                    cx.notify();
                }
            });
        })
        .detach();
    }
}

/// The note as iter-864's chip: the agent in the accent, a quiet "›", the card's name.
pub fn chip(theme: &Theme, cx: &App) -> Option<AnyElement> {
    let text = cx.try_global::<SentNote>()?.0.as_deref()?;
    let (head, body) = text.split_once(" \u{203a} ").unwrap_or(("", text));
    let chip = div()
        .flex()
        .flex_none()
        .min_w_0()
        .max_w(px(sz::cp(520.0)))
        .items_center()
        .gap(px(sz::cp(4.0)))
        .px(px(sz::cp(6.0)))
        .py(px(sz::cp(1.0)))
        .rounded(px(sz::CHIP_RADIUS()))
        .bg(theme.accent.opacity(0.15))
        .whitespace_nowrap()
        .overflow_hidden()
        .font_family(fonts::SANS)
        .text_size(px(sz::CAPTION().0))
        .text_color(theme.text)
        .child(
            div()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.accent)
                .child(head.to_string()),
        )
        .child(div().text_color(theme.text_2).child("\u{203a}"))
        .child(div().min_w_0().text_ellipsis().child(body.to_string()));
    Some(chip.into_any_element())
}

#[cfg(test)]
mod tests {
    use super::words;

    #[test]
    fn where_the_card_went() {
        assert_eq!(
            words("demo-busy", "/a/b/paper.pdf:3", 1),
            "→ demo-busy \u{203a} paper.pdf:3"
        );
        assert_eq!(
            words("claude", "spring.rs:20-22", 3),
            "→ claude \u{203a} spring.rs:20-22 · 3 chips"
        );
        assert_eq!(words("a", "$ ls /tmp", 1), "→ a \u{203a} $ ls /tmp");
    }
}
