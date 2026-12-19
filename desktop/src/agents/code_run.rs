//! A reply's Run button: which code blocks get one (one logical shell line), and the click that
//! asks the shell to type that line into the window's terminal, never with a newline.

use gpui::{Action, Div, SharedString, Stateful, prelude::*, px};

use crate::theme::Theme;
use crate::theme::size::{CARD_BUTTON, cp};

/// Fence tags that are shell.
const SHELL_LANGS: &[&str] = &["sh", "bash", "shell", "zsh", "console", "shellsession"];

/// Commands an untagged block may start with to count as a shell line.
const COMMANDS: &[&str] = &[
    "apt",
    "awk",
    "bash",
    "brew",
    "bun",
    "cargo",
    "cat",
    "cd",
    "chmod",
    "chown",
    "cp",
    "curl",
    "deno",
    "dnf",
    "docker",
    "du",
    "echo",
    "env",
    "export",
    "fd",
    "find",
    "gh",
    "git",
    "go",
    "grep",
    "head",
    "home-manager",
    "journalctl",
    "jq",
    "just",
    "kill",
    "kubectl",
    "less",
    "ln",
    "ls",
    "make",
    "man",
    "mkdir",
    "mv",
    "nix",
    "nix-shell",
    "nixos-rebuild",
    "node",
    "npm",
    "npx",
    "nvim",
    "pacman",
    "pip",
    "pip3",
    "pnpm",
    "ps",
    "python",
    "python3",
    "rg",
    "rm",
    "rsync",
    "rustup",
    "scp",
    "sed",
    "source",
    "ssh",
    "sudo",
    "systemctl",
    "tail",
    "tar",
    "tmux",
    "touch",
    "uv",
    "vim",
    "wget",
    "which",
    "yarn",
    "zsh",
];

/// Type this line into the window's terminal (opened if none), without Enter.
#[derive(Clone, PartialEq, Action)]
#[action(namespace = valerie, no_json)]
pub struct RunInTerminal(pub String);

/// A code card's Run button, in its top right corner one 4 px gap left of the copy button (same
/// size and look), when the block is one shell line.
pub fn corner(lang: &str, lines: &[String], id: &str, theme: &Theme) -> Option<Stateful<Div>> {
    let cmd = runnable(lang, lines)?;
    Some(
        button(format!("run-{id}"), cmd, CARD_BUTTON(), theme)
            .absolute()
            .top(px(cp(4.0)))
            .right(px(cp(8.0) + CARD_BUTTON() + cp(4.0)))
            .bg(theme.code_bg),
    )
}

/// A round button `size` across with the terminal icon; a click dispatches `RunInTerminal(cmd)`.
pub fn button(id: impl Into<SharedString>, cmd: String, size: f32, theme: &Theme) -> Stateful<Div> {
    super::copy::round(id.into(), "terminal", size, theme).on_click(move |_, window, cx| {
        window.dispatch_action(Box::new(RunInTerminal(cmd.clone())), cx)
    })
}

/// The text Run types for a fenced block tagged `lang` with `lines`, or `None` when the block
/// gets no Run button: not shell, or more than one logical line (lines ended by `\` join into
/// one, the way the shell would read them).
pub fn runnable(lang: &str, lines: &[String]) -> Option<String> {
    let lang = lang.trim().to_ascii_lowercase();
    let tagged = SHELL_LANGS.contains(&lang.as_str());
    if !tagged && !lang.is_empty() {
        return None;
    }
    let line = logical_line(lines)?;
    // a console transcript's prompt is not typed
    let line = line
        .strip_prefix("$ ")
        .map(str::trim_start)
        .unwrap_or(&line)
        .to_string();
    if line.is_empty() || line.starts_with('#') || line.chars().any(char::is_control) {
        return None;
    }
    (tagged || looks_like_shell(&line)).then_some(line)
}

/// The block's one logical line (blank lines around it dropped, `\` continuations joined by a
/// space), or `None` for two or more.
fn logical_line(lines: &[String]) -> Option<String> {
    let lines: Vec<&str> = lines
        .iter()
        .map(|l| l.trim_end())
        .skip_while(|l| l.trim().is_empty())
        .collect();
    let end = lines.iter().rposition(|l| !l.trim().is_empty())? + 1;
    let mut out = String::new();
    for (i, l) in lines[..end].iter().enumerate() {
        let l = if i == 0 { l.trim_start() } else { l.trim() };
        let last = i + 1 == end;
        match l.strip_suffix('\\') {
            Some(head) if !last => {
                out.push_str(head.trim_end());
                out.push(' ');
            }
            _ if !last => return None,
            _ => out.push_str(l),
        }
    }
    Some(out.trim().to_string())
}

/// An untagged line reads as a command: it starts with a known command, a path (`./x`, `~/x`,
/// `scripts/x`) or `VAR=value`, and has no code's punctuation.
fn looks_like_shell(line: &str) -> bool {
    let first = line.split_whitespace().next().unwrap_or("");
    let codeish = first.contains('(')
        || line.ends_with(';')
        || line.ends_with('{')
        || line.ends_with('}')
        || line.contains("=>")
        || line.contains("::");
    if codeish {
        return false;
    }
    let path = first.starts_with("./")
        || first.starts_with("~/")
        || first.starts_with('/')
        || (first.contains('/') && !first.contains("//"));
    let assign = first.split_once('=').is_some_and(|(k, _)| {
        !k.is_empty()
            && k.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
    });
    COMMANDS.contains(&first) || path || assign
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(lang: &str, text: &str) -> Option<String> {
        runnable(lang, &text.lines().map(str::to_string).collect::<Vec<_>>())
    }

    #[test]
    fn a_shell_block_runs_its_line_without_a_newline() {
        let cmd = "cd ~/src/public/nix-config && sudo just sys";
        assert_eq!(run("sh", cmd).as_deref(), Some(cmd));
        for lang in ["bash", "shell", "zsh", "console", "SH"] {
            assert_eq!(
                run(lang, &format!("{cmd}\n")).as_deref(),
                Some(cmd),
                "{lang}"
            );
        }
        let typed = run("bash", &format!("\n{cmd}\n\n")).unwrap();
        assert!(!typed.contains(['\n', '\r']), "{typed:?}");
        assert!(!typed.ends_with(char::is_whitespace));
    }

    #[test]
    fn a_console_prompt_is_not_typed() {
        assert_eq!(
            run("console", "$ git status").as_deref(),
            Some("git status")
        );
    }

    #[test]
    fn continuations_join_into_one_line() {
        assert_eq!(
            run("sh", "cargo build \\\n  -p valerie \\\n  --release").as_deref(),
            Some("cargo build -p valerie --release")
        );
    }

    #[test]
    fn multi_line_blocks_and_other_languages_get_no_run() {
        assert_eq!(run("sh", "cd /tmp\nls"), None);
        assert_eq!(run("rust", "cargo build"), None);
        assert_eq!(run("python", "print('hi')"), None);
        assert_eq!(run("sh", ""), None);
        assert_eq!(run("sh", "# a comment"), None);
        assert_eq!(run("sh", "ls \\"), Some("ls \\".into()));
    }

    #[test]
    fn untagged_blocks_run_only_when_they_look_like_a_command() {
        for cmd in [
            "cd ~/src/public/nix-config && sudo just sys",
            "scripts/check --scope full",
            "RUST_LOG=debug cargo run",
            "./build.sh",
        ] {
            assert_eq!(run("", cmd).as_deref(), Some(cmd), "{cmd}");
        }
        for code in [
            "let x = foo(1);",
            "fn main() {}",
            "foo(bar)",
            "x => x + 1",
            "std::env::args()",
            "hello world",
            "https://example.org/x",
        ] {
            assert_eq!(run("", code), None, "{code}");
        }
    }
}
