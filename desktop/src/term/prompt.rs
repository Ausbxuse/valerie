//! `prefix :` (iter-864): a tmux command typed in the header's capsule and run on the column's server, aimed at its pane; the answer's first line, or tmux's error, shows in the column's corner.

use gpui::Context;

use super::keys::Key;
use super::modes::Mode;
use super::view::TermView;

/// What a key does to the command being typed.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    Stay(String),
    Run(String),
    Cancel,
}

/// One key at the prompt (Esc / C-c / C-g leave, Enter runs, Backspace past the start leaves,
/// C-u clears, C-w takes the last word; typed text is added).
pub fn key(mut text: String, k: &Key) -> Step {
    let m = k.mods;
    match k.key.as_str() {
        "escape" => return Step::Cancel,
        "c" | "g" if m.ctrl => return Step::Cancel,
        "enter" if text.trim().is_empty() => return Step::Cancel,
        "enter" => return Step::Run(text),
        "backspace" if text.pop().is_none() => return Step::Cancel,
        "backspace" => {}
        "u" if m.ctrl => text.clear(),
        "w" if m.ctrl => {
            let t = text.trim_end();
            text.truncate(t.rfind(' ').map_or(0, |i| i + 1));
        }
        _ if m.ctrl || m.alt || m.platform => {}
        _ => {
            let typed = k
                .text
                .as_deref()
                .filter(|t| !t.chars().any(char::is_control));
            text.push_str(typed.unwrap_or(""));
        }
    }
    Step::Stay(text)
}

impl TermView {
    pub(super) fn prompt_key(&mut self, text: String, k: &Key, cx: &mut Context<Self>) {
        match key(text, k) {
            Step::Stay(text) => self.mode = Mode::Prompt(text),
            Step::Run(cmd) => self.run_command(cmd, cx),
            Step::Cancel => {}
        }
    }

    /// `cmd` on the column's tmux; its answer comes back as `Out::Answer`.
    pub(super) fn run_command(&mut self, cmd: String, cx: &mut Context<Self>) {
        let outs = self.session.ask(cmd);
        self.apply(outs, cx);
    }

    /// A command's answer in the corner (nothing for a silent success).
    pub(super) fn answered(&mut self, answer: Result<String, String>) {
        let note = match answer {
            Ok(line) => line,
            Err(e) if e.is_empty() => "tmux: the command failed".into(),
            Err(e) => format!("tmux: {e}"),
        };
        if !note.is_empty() {
            self.pointer.copied.say(note);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::term::keys::Mods;

    fn k(name: &str, text: Option<&str>, ctrl: bool) -> Key {
        let mods = Mods {
            ctrl,
            ..Mods::default()
        };
        let text = text.map(str::to_string);
        Key {
            key: name.into(),
            mods,
            text,
        }
    }

    #[test]
    fn typing_running_and_leaving() {
        let s = |t: &str| t.to_string();
        let cases = [
            ("", k("a", Some("a"), false), Step::Stay(s("a"))),
            ("ls", k("space", Some(" "), false), Step::Stay(s("ls "))),
            ("ls", k("enter", None, false), Step::Run(s("ls"))),
            ("  ", k("enter", None, false), Step::Cancel),
            ("ab", k("backspace", None, false), Step::Stay(s("a"))),
            ("", k("backspace", None, false), Step::Cancel),
            ("ls", k("escape", None, false), Step::Cancel),
            ("ls", k("g", None, true), Step::Cancel),
            ("set -g x", k("w", None, true), Step::Stay(s("set -g "))),
            ("set -g x", k("u", None, true), Step::Stay(s(""))),
            ("x", k("b", None, true), Step::Stay(s("x"))),
        ];
        for (text, key_, want) in cases {
            assert_eq!(key(text.into(), &key_), want, "{text:?} {:?}", key_.key);
        }
    }
}
