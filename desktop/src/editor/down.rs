//! Why the editor column has no nvim, and the screen it shows instead (iter-864's): how nvim ended and the last lines of its stderr (ssh's own words for a dropped connection), or why a respawn gave up, then "Enter restarts, q closes".

use gpui::{Div, prelude::*, px};

use crate::fonts;
use crate::theme::{Theme, size as sz};

/// How the nvim process ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ended {
    /// Exit status 0.
    Exited,
    /// Any other status, as the OS prints it ("signal: 9 (SIGKILL)").
    Crashed(String),
    /// The status could not be read.
    WentAway,
}

impl Ended {
    pub fn of(status: std::io::Result<std::process::ExitStatus>) -> Ended {
        match status {
            Ok(s) if s.success() => Ended::Exited,
            Ok(s) => Ended::Crashed(s.to_string()),
            Err(_) => Ended::WentAway,
        }
    }
}

/// Stderr lines kept under the title.
pub const DETAIL_LINES: usize = 12;
const LINE_CHARS: usize = 200;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Down {
    pub title: String,
    pub detail: Vec<String>,
}

impl Down {
    /// A clean quit is calm; anything else says how it ended and shows the stderr tail.
    pub fn after_exit(ended: &Ended, stderr: &str) -> Down {
        let (title, detail) = match ended {
            Ended::Exited => ("nvim exited".into(), Vec::new()),
            Ended::Crashed(status) => (format!("nvim crashed ({status})"), tail(stderr)),
            Ended::WentAway => ("nvim went away".into(), tail(stderr)),
        };
        Down { title, detail }
    }

    /// Title, detail, then the keys the down screen takes.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![self.title.clone()];
        lines.extend(self.detail.iter().cloned());
        lines.push("Enter restarts, q closes".into());
        lines
    }

    /// The screen: its lines in the editor's font on the page.
    pub fn render(&self, page: Div, theme: &Theme) -> Div {
        page.p(px(sz::EDIT_LINE()))
            .flex()
            .flex_col()
            .font_family(fonts::MONO)
            .text_color(theme.text)
            .children(self.lines())
    }
}

/// The last non-empty lines of `s`, each cut to 200 characters.
pub fn tail(s: &str) -> Vec<String> {
    let lines: Vec<&str> = s
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    lines[lines.len().saturating_sub(DETAIL_LINES)..]
        .iter()
        .map(|l| l.chars().take(LINE_CHARS).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn check_tail() {
        let long = "x".repeat(250);
        let many: String = (1..=20).map(|i| format!("e{i}\n")).collect();
        let table: Vec<(&str, Vec<String>)> = vec![
            ("", vec![]),
            ("a\n\n  \nb  \n", vec!["a".into(), "b".into()]),
            (&long, vec!["x".repeat(200)]),
        ];
        for (input, want) in table {
            assert_eq!(tail(input), want, "{input:?}");
        }
        assert_eq!(tail(&many).first().map(String::as_str), Some("e9"));
    }

    #[test]
    fn check_after_exit() {
        let err = "Connection to hub1 closed by remote host.\n\n";
        let table = [
            (Ended::Exited, vec!["nvim exited"]),
            (
                Ended::Crashed("exit status: 255".into()),
                vec![
                    "nvim crashed (exit status: 255)",
                    "Connection to hub1 closed by remote host.",
                ],
            ),
            (
                Ended::WentAway,
                vec![
                    "nvim went away",
                    "Connection to hub1 closed by remote host.",
                ],
            ),
        ];
        for (ended, want) in table {
            let mut want: Vec<String> = want.into_iter().map(String::from).collect();
            want.push("Enter restarts, q closes".into());
            assert_eq!(Down::after_exit(&ended, err).lines(), want, "{ended:?}");
        }
    }
}
