//! What a Codex pane shows beyond its rollout: its approval prompt ("Would you like to run the
//! following command?" over numbered choices) as an `Ask`, and its queued follow-up inputs.

use valerie_proto::Ask;

use crate::agents::ask;

/// How Codex's approval prompts begin.
const ASKING: [&str; 4] = [
    "Would you like to",
    "Do you want to",
    "Approval requested",
    "needs your approval",
];

/// The approval prompt on screen, read as Claude Code's are: the question from its first line
/// down (the conversation above it left out), a `$ command` line as the command, the key hints
/// "(y)" off the choices.
pub fn asked(screen: &str) -> Option<Ask> {
    let mut found = ask::read(screen)?;
    let lines: Vec<String> = std::iter::once(found.title.clone())
        .chain(found.detail.iter().cloned())
        .collect();
    let start = lines
        .iter()
        .rposition(|l| ASKING.iter().any(|a| l.contains(a)))?;
    found.title = lines[start].clone();
    found.detail = lines[start + 1..].to_vec();
    if let Some(at) = found.detail.iter().position(|l| l.starts_with("$ ")) {
        found.command = found.detail.remove(at)[2..].to_owned();
    }
    for choice in &mut found.choices {
        choice.label = unhinted(&choice.label).to_owned();
    }
    Some(found)
}

/// A label without its key hint: "Yes, proceed (y)" is "Yes, proceed".
fn unhinted(label: &str) -> &str {
    let Some(open) = label.rfind(" (") else {
        return label;
    };
    let hint = &label[open + 2..];
    let short = hint
        .strip_suffix(')')
        .is_some_and(|k| k.chars().count() <= 3);
    if short {
        &label[..open]
    } else {
        label
    }
}

/// The follow-up inputs Codex holds while it works, oldest first: the `↳` rows under its
/// "• Queued follow-up …" heading, a row's wrapped lines joined back.
pub fn queued(screen: &str) -> Vec<String> {
    let lines: Vec<&str> = screen.lines().map(str::trim_end).collect();
    let Some(head) = lines
        .iter()
        .rposition(|l| l.trim_start().starts_with("• Queued follow-up"))
    else {
        return Vec::new();
    };
    let mut out: Vec<String> = Vec::new();
    for line in &lines[head + 1..] {
        if let Some(text) = line.trim_start().strip_prefix("↳ ") {
            out.push(text.to_owned());
        } else if line.starts_with("    ") && !out.is_empty() {
            let last = out.last_mut().expect("not empty");
            last.push('\n');
            last.push_str(line.trim_start());
        } else {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const APPROVAL: &str = "• Explored\n  └ Read build.rs\n\n\
  Would you like to run the following command?\n\n\
  Reason: clean the stale build output\n\n\
  $ rm -rf build\n\n\
› 1. Yes, proceed (y)\n\
  2. Yes, and don't ask again for commands that start with `rm -rf` (p)\n\
  3. No, and tell Codex what to do differently (esc)\n\n\
  Press enter to confirm or esc to cancel\n";

    #[test]
    fn approval_prompt_is_an_ask() {
        let ask = asked(APPROVAL).expect("an ask");
        assert_eq!(ask.title, "Would you like to run the following command?");
        assert_eq!(ask.detail, ["Reason: clean the stale build output"]);
        assert_eq!(ask.command, "rm -rf build");
        let labels: Vec<&str> = ask.choices.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(
            labels,
            [
                "Yes, proceed",
                "Yes, and don't ask again for commands that start with `rm -rf`",
                "No, and tell Codex what to do differently",
            ]
        );
        assert_eq!((ask.selected, ask.choices[1].key.as_str()), (0, "2"));
        let working = "• Working (2s • esc to interrupt)\n\n› Ask Codex to do anything\n";
        assert_eq!(asked(working), None);
    }

    #[test]
    fn queued_inputs_in_order() {
        let screen = "• Working (1m 2s • esc to interrupt)\n\
• Queued follow-up inputs\n  ↳ run the tests\n  ↳ then the lint,\n    and fix it\n\
  shift + ← edit last queued message\n\n› \n";
        assert_eq!(
            queued(screen),
            ["run the tests", "then the lint,\nand fix it"]
        );
        assert!(queued("› Ask Codex to do anything").is_empty());
    }
}
