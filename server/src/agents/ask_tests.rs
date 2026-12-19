//! Tests of `ask`: Claude Code's prompts as tmux captures them (from valerie-old's fixtures:
//! contract/hub-preview.json, crates/agent/src/agenthub/fixtures/menu.json and the menu pins
//! of crates/valerie-agents/tests/screen_menus.rs), read into questions.

use super::*;

const BOXED: &str = "\
● I will rename the column in the migration.

╭──────────────────────────────────────────────────────────────╮
│ Bash command                                                 │
│                                                              │
│   psql -c \"ALTER TABLE runs RENAME COLUMN t TO at\"           │
│   Rename the column                                          │
│                                                              │
│ Do you want to proceed?                                      │
│ ❯ 1. Yes                                                     │
│   2. Yes, and don't ask again for psql commands in this project│
│   3. No, and tell Claude what to do differently (esc)        │
╰──────────────────────────────────────────────────────────────╯
";

const RULED: &str = "\
● Bash(cargo vendor vendor/)
  ⎿  Running…

────────────────────────────────────────────────────────────────
 Bash command

   cargo vendor vendor/
   Vendor the dependencies

 Do you want to proceed?
 ❯ 1. Yes
   2. Yes, and don't ask again for cargo vendor commands in /home/user/project-1
   3. No, and tell Claude what to do differently (esc)
";

const EDIT: &str = "\
────────────────────────────────────────────────────────────────
 Edit file
 src/spring.rs
╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
 40      fn step(&mut self) {
 41 -        self.x += v;
 41 +        if settled {
╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌╌
 Do you want to make this edit to spring.rs?
   1. Yes
 ❯ 2. Yes, allow all edits during this session (shift+tab)
   3. No, and tell Claude what to do differently (esc)
";

const TABS: &str = "\
● I've laid out the plan. Let me know your preferences.
 ←  ☐ Horizon rule  ☐ Scaling axes  ☐ CLI command  ✔ Submit  →

How should each task's horizon (max episode length) be set?

❯ 1. Max success time + 10% (Recommended)
     Per task: longest first-success time, plus 10%.
  2. 95th-pct success time × 1.2
     Robust to one freakishly slow success.
  3. Type something.
────────────────────────────────
  4. Chat about this

Enter to select · Tab/Arrow keys to navigate · Esc to cancel
";

const DRAFT_UNDER: &str = "\
╭──────────────────────────────────────╮
│ Bash command                         │
│   rm -rf build                       │
│ Do you want to proceed?              │
│ ❯ 1. Yes                             │
│   2. No, and tell Claude what to do  │
╰──────────────────────────────────────╯
────────────────────────────────
❯ something I'm typing in tmux
────────────────────────────────
  ⏵⏵ auto mode on (shift+tab to cycle)
";

const MODELS: &str = "   Select model
   ❯ 1. Default (recommended) ✔  Sonnet 5 · Efficient for routine tasks
     2. Sonnet                   Sonnet 5 · Efficient for routine tasks
   ↓ 3. Fable                    Fable 5.1 · Most capable for your hardest
      … +3 models
   Enter to set as default · s to use this session only · q to cancel";

const PLAIN: &str =
    "Do you want to proceed?\n❯ 1. Yes\n  2. No, and tell Claude what to do differently (esc)";

const A_LIST_THEN_THE_BOX: &str = "\
❯ 1. don't add the needs you. keep the sessions fixed

● Done.

────────────────────────────────────────
❯
────────────────────────────────────────
  ? for shortcuts";

fn ask(title: &str, detail: &[&str], command: &str, labels: &[&str], selected: usize) -> Ask {
    let choices = labels.iter().enumerate();
    Ask {
        title: title.into(),
        detail: detail.iter().map(|d| d.to_string()).collect(),
        command: command.into(),
        choices: choices
            .map(|(i, label)| Choice {
                key: (i + 1).to_string(),
                label: label.to_string(),
                typed: label.starts_with("Type something"),
                ..Choice::default()
            })
            .collect(),
        selected,
        since_ms: 0,
    }
}

const PROCEED: &str = "Do you want to proceed?";
const NO: &str = "No, and tell Claude what to do differently (esc)";

#[test]
fn permission_prompts_read_as_questions() {
    let check = [
        (
            BOXED,
            Some(ask(
                "Bash command",
                &["Rename the column", PROCEED],
                "psql -c \"ALTER TABLE runs RENAME COLUMN t TO at\"",
                &[
                    "Yes",
                    "Yes, and don't ask again for psql commands in this project",
                    NO,
                ],
                0,
            )),
        ),
        (
            RULED,
            Some(ask(
                "Bash command",
                &["Vendor the dependencies", PROCEED],
                "cargo vendor vendor/",
                &[
                    "Yes",
                    "Yes, and don't ask again for cargo vendor commands in /home/user/project-1",
                    NO,
                ],
                0,
            )),
        ),
        (
            EDIT,
            Some(ask(
                "Edit file",
                &[
                    "src/spring.rs",
                    "Do you want to make this edit to spring.rs?",
                ],
                "",
                &[
                    "Yes",
                    "Yes, allow all edits during this session (shift+tab)",
                    NO,
                ],
                1,
            )),
        ),
    ];
    for (screen, want) in check {
        assert_eq!(read(screen), want, "{screen}");
    }
}

#[test]
fn menus_read_as_questions() {
    let check = [
        (
            TABS,
            Some(ask(
                ASKED,
                &["How should each task's horizon (max episode length) be set?"],
                "",
                &[
                    "Max success time + 10% (Recommended)",
                    "95th-pct success time × 1.2",
                    "Type something.",
                    "Chat about this",
                ],
                0,
            )),
        ),
        (
            DRAFT_UNDER,
            Some(ask(
                "Bash command",
                &[PROCEED],
                "rm -rf build",
                &["Yes", "No, and tell Claude what to do"],
                0,
            )),
        ),
        (
            MODELS,
            Some(ask(
                "Select model",
                &[],
                "",
                &["Default (recommended) ✔", "Sonnet", "Fable"],
                0,
            )),
        ),
        (PLAIN, Some(ask(PROCEED, &[], "", &["Yes", NO], 0))),
        (A_LIST_THEN_THE_BOX, None),
        ("● Done.\n\n❯ \n", None),
    ];
    for (screen, want) in check {
        assert_eq!(read(screen), want, "{screen}");
    }
}

/// A question taking several (valerie-old's hub/test_screen_reader.py), and one with free text.
#[test]
fn several_and_free_text_read_as_questions() {
    let rule = "─".repeat(80);
    let several = format!(
        "{rule}\n←  ☒ What's off  ✔ Submit  →\n\n│ Pick any that apply.\n\n\
         ❯ 1. [ ] Hard to find my way\n         Everything is behind the sheet.\n\
         \u{20} 2. [✔] Too much at once\n  3. [ ] Type something\n     Submit\n{rule}\n\
         \u{20} 4. Chat about this\n\nEnter to select · ↑/↓ to navigate · Esc to cancel\n"
    );
    let ask = read(&several).unwrap();
    let got: Vec<_> = ask
        .choices
        .iter()
        .map(|c| (c.key.as_str(), c.label.as_str(), c.checked, c.typed))
        .collect();
    assert_eq!(
        got,
        [
            ("1", "Hard to find my way", Some(false), false),
            ("2", "Too much at once", Some(true), false),
            ("3", "Type something", Some(false), true),
            (SUBMIT, "Submit", None, false),
            ("4", "Chat about this", None, false),
        ]
    );
    assert_eq!(
        (ask.title.as_str(), ask.detail.as_slice(), ask.selected),
        (ASKED, &["Pick any that apply.".to_owned()][..], 0)
    );
    let on_submit = several
        .replace("❯ 1.", "  1.")
        .replace("     Submit", "❯    Submit");
    assert_eq!(read(&on_submit).unwrap().selected, 3);
    let on_chat = several
        .replace("❯ 1.", "  1.")
        .replace("  4. Chat", "❯ 4. Chat");
    assert_eq!(read(&on_chat).unwrap().selected, 4);

    let one = "Which colour?\n\n❯ 1. Red\n  2. Blue\n  3. Type something.\n";
    let ask = read(one).unwrap();
    let typed: Vec<_> = ask.choices.iter().map(|c| (c.typed, c.checked)).collect();
    assert_eq!(typed, [(false, None), (false, None), (true, None)]);
}
