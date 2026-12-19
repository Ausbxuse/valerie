//! The one table of the window's keys (iter-864's core keymap `KEYS`): each action, its name in
//! `[keys]`, its default chords and its section in the keys panel. The keymap, the palette and
//! the keys panel all read it.

use crate::shell::keymap::Action;

/// One action's row.
pub struct Binding {
    pub action: Action,
    /// Its name in `[keys]`: `"alt+d" = "shell.toggle"`.
    pub name: &'static str,
    /// The default chords as `[keys]` spells them (none: the palette only).
    pub chords: &'static [&'static str],
    pub section: &'static str,
}

/// The keys panel's sections, in its order.
pub const SECTIONS: [&str; 4] = ["Columns", "Focus", "Windows", "App"];

const fn b(
    action: Action,
    name: &'static str,
    chords: &'static [&'static str],
    section: &'static str,
) -> Binding {
    Binding {
        action,
        name,
        chords,
        section,
    }
}

use crate::views::model::Op;
use Action as A;

pub const BINDINGS: &[Binding] = &[
    b(A::ToggleAgent, "shell.toggle", &["alt+d"], "Columns"),
    b(A::AgentTerminal, "agent.terminal", &["alt+s"], "Columns"),
    b(
        A::NewTerminal,
        "terminal.new",
        &["alt+space", "alt+shift+space"],
        "Columns",
    ),
    b(A::TerminalDrawer, "drawer.toggle", &["alt+`"], "Columns"),
    b(A::Browser, "browser.toggle", &["alt+b"], "Columns"),
    b(A::Viewer, "preview.toggle", &["alt+v"], "Columns"),
    b(A::Todo, "todo.toggle", &["alt+c"], "Columns"),
    b(A::Files, "files.open", &[], "Columns"),
    b(A::Close, "pane.close", &["alt+a"], "Columns"),
    b(A::Maximise, "pane.full", &["alt+f"], "Columns"),
    b(
        A::MoveLeft,
        "pane.move_prev",
        &["alt+shift+h", "alt+,"],
        "Columns",
    ),
    b(
        A::MoveRight,
        "pane.move_next",
        &["alt+shift+l", "alt+."],
        "Columns",
    ),
    b(A::WidthPreset, "column.width", &["alt+0"], "Columns"),
    b(A::Wider, "column.grow", &["alt+="], "Columns"),
    b(A::Narrower, "column.shrink", &["alt+-"], "Columns"),
    b(
        A::DividerLeft,
        "column.divider_left",
        &["ctrl+alt+h"],
        "Columns",
    ),
    b(
        A::DividerRight,
        "column.divider_right",
        &["ctrl+alt+l"],
        "Columns",
    ),
    b(A::EqualSplit, "column.balance", &["alt+m"], "Columns"),
    b(A::Views(Op::Step(1)), "views.more", &["alt+]"], "Columns"),
    b(A::Views(Op::Step(-1)), "views.fewer", &["alt+["], "Columns"),
    b(A::Views(Op::Next), "views.next", &["alt+\\"], "Columns"),
    b(A::Views(Op::Set(1)), "views.1", &["ctrl+alt+1"], "Columns"),
    b(A::Views(Op::Set(2)), "views.2", &["ctrl+alt+2"], "Columns"),
    b(A::Views(Op::Set(3)), "views.3", &["ctrl+alt+3"], "Columns"),
    b(A::Views(Op::Set(4)), "views.4", &["ctrl+alt+4"], "Columns"),
    b(A::FocusLeft, "focus.left", &["alt+h"], "Focus"),
    b(A::FocusRight, "focus.right", &["alt+l"], "Focus"),
    b(A::FocusPrevious, "focus.previous", &[], "Focus"),
    b(A::NextWindow, "agent.next", &["alt+j"], "Windows"),
    b(A::PrevWindow, "agent.prev", &["alt+k"], "Windows"),
    b(A::Desk(0), "window.1", &["alt+q"], "Windows"),
    b(A::Desk(1), "window.2", &["alt+w"], "Windows"),
    b(A::Desk(2), "window.3", &["alt+e"], "Windows"),
    b(A::Desk(3), "window.4", &["alt+r"], "Windows"),
    b(A::Desk(4), "window.5", &["alt+t"], "Windows"),
    b(A::Session(0), "session.1", &["alt+1"], "Windows"),
    b(A::Session(1), "session.2", &["alt+2"], "Windows"),
    b(A::Session(2), "session.3", &["alt+3"], "Windows"),
    b(A::Session(3), "session.4", &["alt+4"], "Windows"),
    b(A::Session(4), "session.5", &["alt+5"], "Windows"),
    b(A::MoveDesk(0), "window.move.1", &["alt+shift+q"], "Windows"),
    b(A::MoveDesk(1), "window.move.2", &["alt+shift+w"], "Windows"),
    b(A::MoveDesk(2), "window.move.3", &["alt+shift+e"], "Windows"),
    b(A::MoveDesk(3), "window.move.4", &["alt+shift+r"], "Windows"),
    b(A::MoveDesk(4), "window.move.5", &["alt+shift+t"], "Windows"),
    b(A::DeskBefore, "window.last", &["alt+;"], "Windows"),
    b(A::Overview, "window.overview", &["alt+tab"], "Windows"),
    b(A::Waiting, "window.attention", &["alt+o"], "Windows"),
    b(A::Origin, "window.origin", &["alt+shift+o"], "Windows"),
    b(A::NewDesk, "window.new", &["alt+enter"], "Windows"),
    b(A::ShellHost, "shell.host", &["alt+shift+enter"], "Windows"),
    b(
        A::NewEmptyDesk,
        "window.new_empty",
        &["alt+shift+n"],
        "Windows",
    ),
    b(A::RenameWindow, "window.rename", &[], "Windows"),
    b(A::WindowDir, "window.cd", &[], "Windows"),
    b(A::CloseDesk, "window.close", &["alt+shift+a"], "Windows"),
    b(A::GotoOpen, "goto.open", &["alt+p"], "App"),
    b(A::PaletteOpen, "palette.open", &["ctrl+shift+p"], "App"),
    b(A::AgentNav, "agent.navigator", &["alt+'"], "App"),
    b(A::Peek, "agent.peek", &["alt+/"], "App"),
    b(A::NewTask, "task.new", &["alt+i"], "App"),
    b(A::KeysHelp, "keys.help", &["f1"], "App"),
    b(A::SettingsOpen, "settings.open", &["ctrl+,"], "App"),
    b(A::Emoji, "emoji.open", &["super+."], "App"),
    b(A::RestartNow, "app.update", &[], "App"),
    b(A::ImportOld, "app.import_old", &[], "App"),
    b(A::PhoneSelection, "phone.send_selection", &[], "App"),
    b(A::PhoneClipboard, "phone.send_clipboard", &[], "App"),
    b(A::PhoneFile, "phone.send_file", &[], "App"),
];

/// The action `[keys]` calls `name`.
pub fn named(name: &str) -> Option<Action> {
    BINDINGS.iter().find(|b| b.name == name).map(|b| b.action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_sections_are_sound() {
        for (i, b) in BINDINGS.iter().enumerate() {
            assert!(SECTIONS.contains(&b.section), "{}", b.name);
            let again = BINDINGS[i + 1..]
                .iter()
                .any(|o| o.name == b.name || o.action == b.action);
            assert!(!again, "{} twice", b.name);
        }
        assert_eq!(named("shell.toggle"), Some(A::ToggleAgent));
    }
}
