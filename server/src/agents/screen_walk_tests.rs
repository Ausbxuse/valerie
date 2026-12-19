//! Tests of the screen walk on the panes iter-864's hub was tested with (Claude Code, Codex).

use super::conversation;
use valerie_proto::{Role, ToolKind};

fn roles(screen: &[&str]) -> Vec<Role> {
    conversation(&screen.join("\n"))
        .iter()
        .map(|m| m.role)
        .collect()
}

#[test]
fn a_claude_screen_reads_as_prompts_replies_and_steps() {
    let screen = [
        " ~/src/app",
        "❯ claude",
        "",
        "❯ fix the build please",
        "",
        "● I'll look at the error first.",
        "",
        "● Bash(gradle build)",
        "  ⎿  BUILD SUCCESSFUL",
        "",
        "● Fixed: a missing import.",
        "  It builds now.",
        "",
        "✻ Churned for 16s · done 3:24 PM",
        "",
        "※ recap: We fixed the build. Next, run the tests.",
        "  (disable recaps in /config)",
        "",
        "────────────────────────",
        "❯ ",
        "────────────────────────",
        "  ⏵⏵ auto mode on (shift+tab to cycle) · ← for agents",
    ];
    let m = conversation(&screen.join("\n"));
    let roles: Vec<Role> = m.iter().map(|m| m.role).collect();
    assert_eq!(
        roles,
        [Role::User, Role::Assistant, Role::Tool, Role::Assistant]
    );
    assert_eq!(m[0].text, "fix the build please");
    assert_eq!(m[3].text, "Fixed: a missing import.\nIt builds now.");
    let tool = m[2].tool.as_ref().unwrap();
    assert_eq!(
        (m[2].text.as_str(), tool.kind),
        ("gradle build", ToolKind::Execute)
    );
    assert_eq!(
        (tool.command.as_str(), tool.output.as_str()),
        ("gradle build", "BUILD SUCCESSFUL")
    );
}

#[test]
fn a_codex_screen_reads_too() {
    let screen = [
        ">_ OpenAI Codex (v0.164.0)",
        "",
        "› what changed?",
        "",
        "• Explored",
        "  └ Read app.py",
        "",
        "• Two files changed: app.py and README.md.",
        "",
        "› Ask Codex to do anything",
        "",
        "  GPT-6.1-Sol medium · ~/src · weekly 91% left",
    ];
    assert_eq!(roles(&screen), [Role::User, Role::Tool, Role::Assistant]);
}

#[test]
fn a_draft_in_the_box_is_not_a_message() {
    let screen = [
        "● Done.",
        "",
        "────────",
        "❯ something I am still typing",
        "────────",
        "  ⏵⏵ auto mode on",
    ];
    assert_eq!(roles(&screen), [Role::Assistant]);
}

#[test]
fn a_spinner_and_a_shell_prompt_are_not_said() {
    let screen = [
        "~/src/x on main",
        "❯ ls",
        "❯ do it",
        "● On it.",
        "✶ Deciphering… (41s · ↓ 1.2k tokens · esc to interrupt)",
    ];
    let m = conversation(&screen.join("\n"));
    assert_eq!(m.len(), 2, "{m:?}");
    assert_eq!((m[0].role, m[0].text.as_str()), (Role::User, "do it"));
}
