//! The window's keys: a chord in, the shell's action out (bound by `keys::bind`).

/// A key with its modifiers, as the platform reports it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Chord<'a> {
    pub key: &'a str,
    pub alt: bool,
    pub shift: bool,
    pub ctrl: bool,
    pub platform: bool,
}

/// What a window key does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    FocusLeft,
    FocusRight,
    /// The column focused before this one (iter-864 `prefix ;`, tmux's last-pane).
    FocusPrevious,
    MoveLeft,
    MoveRight,
    /// The focused column the window wide, and back.
    Maximise,
    Wider,
    Narrower,
    /// The focused column's next width preset.
    WidthPreset,
    /// The line beside the focused column a tenth left / right.
    DividerLeft,
    DividerRight,
    /// Every column an equal share.
    EqualSplit,
    /// The window's views: how many columns show at once, and their arrangement.
    Views(crate::views::model::Op),
    /// Close the focused column (never the agent's).
    Close,
    /// The agent column, and back to the column used last.
    ToggleAgent,
    /// The window's agent column with its composer typing (iter-864 `Alt-/`, peek).
    Peek,
    /// On the agent column: the thread ↔ the agent's own terminal.
    AgentTerminal,
    NextWindow,
    PrevWindow,
    /// The agent waiting for you.
    Waiting,
    /// Back to the window the `Alt-o` chain began on.
    Origin,
    /// A new terminal column right of the focused one.
    NewTerminal,
    /// The terminal used last, and from a terminal back to the column before (`Alt-\``).
    TerminalDrawer,
    /// The todo column, opened or closed.
    Todo,
    /// Go to anything: columns, agents, files, actions.
    GotoOpen,
    /// The command palette: the actions only.
    PaletteOpen,
    /// The agent navigator.
    AgentNav,
    /// The new-task sheet.
    NewTask,
    /// A viewer beside the focused editor's PDF or typst file, opened or closed.
    Viewer,
    /// A browser column (Alt-b).
    Browser,
    /// The files column (yazi) on the window's folder (the palette only).
    Files,
    /// Into the newest installed build now (the palette only; a live update waits for a quiet
    /// moment by itself).
    RestartNow,
    ImportOld,
    /// The selection, the clipboard or the focused column's file to the phone (the palette only).
    PhoneSelection,
    PhoneClipboard,
    PhoneFile,
    /// Window 1–5 (from 0), shown.
    Desk(usize),
    /// The window shown before this one.
    DeskBefore,
    /// The windows overview: each window's columns as cards (`Alt-Tab`).
    Overview,
    /// The shown window moved to place 1–5 in the rail.
    MoveDesk(usize),
    /// A new window with a shell in this one's directory.
    NewDesk,
    /// A host session's tab (Alt-1..5, 0-based): that machine's windows.
    Session(usize),
    /// Alt-Shift-Enter: the hosts picker; a pick opens a window whose shells run there.
    ShellHost,
    /// A new empty window in this one's directory.
    NewEmptyDesk,
    /// The shown window's name, as a field (iter-864 `prefix ,`).
    RenameWindow,
    /// The shown window's folder, picked (iter-864 "Window: change directory").
    WindowDir,
    /// Close the shown window, once asked.
    CloseDesk,
    /// The keys panel (F1), opened or closed.
    KeysHelp,
    SettingsOpen,
    /// Super-.: the emoji, typed where the keyboard was (iter-864's own chord, IBus's emoji key).
    Emoji,
}

/// The action a chord runs in this run's keymap (`keys::bind`: the table and `[keys]`); `None`
/// leaves the key to the focused column.
pub fn action(chord: Chord) -> Option<Action> {
    crate::keys::bind::current().action(chord)
}

/// Whether a held key's repeats run the action again: moves and widths do; a close, a toggle or
/// an opened sheet runs once per press (a held Alt-a closes one column, not every column).
pub fn repeats(action: Action) -> bool {
    use Action::*;
    matches!(
        action,
        FocusLeft
            | FocusRight
            | MoveLeft
            | MoveRight
            | Wider
            | Narrower
            | DividerLeft
            | DividerRight
            | NextWindow
            | PrevWindow
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_repeats_only_move() {
        use Action::*;
        for (action, want) in [
            (FocusLeft, true),
            (MoveRight, true),
            (Wider, true),
            (NextWindow, true),
            (Close, false),
            (Maximise, false),
            (ToggleAgent, false),
            (NewTerminal, false),
            (Todo, false),
            (GotoOpen, false),
            (AgentNav, false),
            (Viewer, false),
        ] {
            assert_eq!(repeats(action), want, "{action:?}");
        }
    }
}
