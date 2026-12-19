//! The command palette's rows: every action of the keys table (`keys::table`), named as
//! iter-864 named it ("Move column left") with its chords in this run's keymap ("Alt-Shift-h  Alt-,"),
//! so the palette never keeps a second copy of the bindings.

use crate::keys::{bind, table};
use crate::shell::keymap::Action;

use super::about::about;
use super::item::{Go, Item, Kind};

/// The palette's rows, in the table's order.
pub fn items() -> Vec<Item> {
    let map = bind::current();
    table::BINDINGS
        .iter()
        .map(|b| item(b.action, &map.labels(b.action)))
        .collect()
}

fn item(action: Action, chords: &[String]) -> Item {
    let mut it = Item::new(Kind::Action, name(action), about(action), Go::Run(action));
    it.trail = chords.join("  ");
    it
}

/// The action as iter-864's palette and keys panel name it ("Move column left").
pub fn name(action: Action) -> String {
    use crate::views::model::Op;
    use Action as A;
    let words = match action {
        A::Desk(n) => return format!("Window {}", n + 1),
        A::MoveDesk(n) => return format!("Move window to {}", n + 1),
        A::Session(n) => return format!("Host session {}", n + 1),
        A::Views(Op::Set(1)) => "1 view",
        A::Views(Op::Set(n)) => return format!("{n} views"),
        A::Views(Op::Step(d)) if d > 0 => "More views",
        A::Views(Op::Step(_)) => "Fewer views",
        A::Views(Op::Next) => "Next arrangement",
        A::ToggleAgent => "Agent ↔ last column",
        A::AgentTerminal => "Agent terminal",
        A::NewTerminal => "New terminal",
        A::TerminalDrawer => "Terminal drawer",
        A::Browser => "Browser column",
        A::Viewer => "PDF preview",
        A::Todo => "Todo file",
        A::Files => "Files",
        A::Close => "Close column",
        A::Maximise => "Maximise column",
        A::MoveLeft => "Move column left",
        A::MoveRight => "Move column right",
        A::WidthPreset => "Column width preset",
        A::Wider => "Column wider",
        A::Narrower => "Column narrower",
        A::DividerLeft => "Divider left",
        A::DividerRight => "Divider right",
        A::EqualSplit => "Equal split",
        A::FocusLeft => "Focus left",
        A::FocusRight => "Focus right",
        A::FocusPrevious => "Previous column",
        A::NextWindow => "Next window",
        A::PrevWindow => "Previous window",
        A::DeskBefore => "The window before",
        A::Overview => "Overview",
        A::Waiting => "Agent waiting",
        A::Origin => "Back to the origin",
        A::NewDesk => "New window",
        A::ShellHost => "Shell on another host",
        A::NewEmptyDesk => "New empty window",
        A::RenameWindow => "Rename window",
        A::WindowDir => "Window: change directory",
        A::CloseDesk => "Close window",
        A::GotoOpen => "Go to anything",
        A::PaletteOpen => "Command palette",
        A::AgentNav => "Agent navigator",
        A::Peek => "Peek at the agent",
        A::NewTask => "New agent task",
        A::KeysHelp => "Keys panel",
        A::SettingsOpen => "Settings",
        A::Emoji => "Emoji",
        A::RestartNow => "Update valerie now",
        A::ImportOld => "Import windows from the old app",
        A::PhoneSelection => "Send the selection to the phone",
        A::PhoneClipboard => "Send the clipboard to the phone",
        A::PhoneFile => "Send the file to the phone",
    };
    words.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_a_row_with_its_chords() {
        let rows: Vec<Item> = table::BINDINGS
            .iter()
            .map(|b| item(b.action, &bind::Keymap::new("").labels(b.action)))
            .collect();
        let row = |name: &str| rows.iter().find(|r| r.label == name).cloned();
        let left = row("Move column left").expect("Move column left");
        assert_eq!(left.trail, "Alt-Shift-h  Alt-,");
        assert_eq!(left.go, Go::Run(Action::MoveLeft));
        assert_eq!(row("Focus left").map(|r| r.trail), Some("Alt-h".into()));
        assert_eq!(row("Keys panel").map(|r| r.trail), Some("F1".into()));
        assert_eq!(row("Files").map(|r| r.trail), Some(String::new()));
        let mut names: Vec<&str> = rows.iter().map(|r| r.label.as_str()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), rows.len());
    }

    #[test]
    fn names_are_the_old_titles() {
        assert_eq!(name(Action::ToggleAgent), "Agent ↔ last column");
        assert_eq!(name(Action::WindowDir), "Window: change directory");
        assert_eq!(name(Action::Desk(0)), "Window 1");
        assert_eq!(name(Action::MoveDesk(2)), "Move window to 3");
    }
}
