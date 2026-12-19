//! The terminal's key tables: live keys and the prefix (C-f, or the user's tmux config's; what modes.rs does), copy mode's keys (what copy.rs does), and the keys panel's groups made from them.

use alacritty_terminal::{selection::SelectionType, vi_mode::ViMotion};

use super::keys::Key;
use super::prefix::{self, Config};
pub use super::prefix_keys::{Prefix, prefix};
use crate::keys::local::{Group, Key as Row, find, group, k};
use crate::shell::keymap::Action;

/// What a live key does before tmux sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Live {
    Prefix,
    /// Copy mode; true: a page up as it starts.
    Copy(bool),
    /// A window key the terminal's own (iter-864: Alt-g and Alt-z maximise as tmux's zoom).
    Window(Action),
    /// The last command and its output to the window's agent.
    SendLast,
}

const LIVE: &[Row<Live>] = &[
    k(
        &["pageup"],
        Live::Copy(true),
        "Copy mode, a page up (not in full-screen programs)",
    ),
    k(
        &["alt+g", "alt+z"],
        Live::Window(Action::Maximise),
        "Maximise the terminal (tmux's zoom), and back",
    ),
    k(
        &["alt+y", "alt+shift+y"],
        Live::SendLast,
        "The last command and its output to the agent",
    ),
];

/// A live key's action (None: it goes to tmux); `alt_screen`: a full-screen program has the
/// screen, so PageUp is its.
pub fn live(key: &Key, alt_screen: bool) -> Option<Live> {
    live_in(prefix::config(), key, alt_screen)
}

/// `live` under the config `c`.
pub fn live_in(c: &Config, key: &Key, alt_screen: bool) -> Option<Live> {
    let spelled = spell(key)?;
    if spelled == c.key {
        return Some(Live::Prefix);
    }
    let act = find(LIVE, &spelled);
    act.filter(|a| *a != Live::Copy(true) || !alt_screen)
}

/// A chord as the tables spell it (`ctrl+f`, `alt+shift+y`, `pageup`); none for Ctrl-Alt.
pub(super) fn spell(key: &Key) -> Option<String> {
    let (m, name) = (key.mods, key.key.as_str());
    let shift = if m.shift { "shift+" } else { "" };
    match (m.ctrl, m.alt) {
        (true, false) if !m.shift => Some(format!("ctrl+{name}")),
        (false, true) => Some(format!("alt+{shift}{name}")),
        (false, false) if !m.shift && !m.platform => Some(name.to_string()),
        _ => None,
    }
}

/// A copy-mode key's action.
#[derive(Clone, Copy, Debug)]
pub enum Act {
    Leave,
    /// Clear the selection, or with none leave.
    Escape,
    /// Copy the selection and leave (nothing without one).
    Enter,
    /// Half a page: 1 up, -1 down.
    Half(i32),
    /// A page; true: up.
    Page(bool),
    /// Lines up (negative: down).
    Lines(i32),
    Move(ViMotion),
    Select(SelectionType),
    Yank,
    Top,
    Bottom,
    /// Type a search; true: forward.
    Search(bool),
    /// The next match; true: in the search's direction.
    Next(bool),
}

/// Ctrl chords, whatever the other modifiers.
pub const CTRL: &[Row<Act>] = &[
    k(&["ctrl+c", "ctrl+[", "ctrl+g"], Act::Leave, "Leave"),
    k(&["ctrl+u"], Act::Half(1), "Half a page up"),
    k(&["ctrl+d"], Act::Half(-1), "Half a page down"),
    k(&["ctrl+b"], Act::Page(true), "A page up"),
    k(&["ctrl+f"], Act::Page(false), "A page down"),
    k(&["ctrl+y"], Act::Lines(1), "A line up"),
    k(&["ctrl+e"], Act::Lines(-1), "A line down"),
    k(
        &["ctrl+v"],
        Act::Select(SelectionType::Block),
        "Block selection",
    ),
];

/// Named keys, by name.
pub const NAMED: &[Row<Act>] = &[
    k(&["escape"], Act::Escape, "Clear the selection, or leave"),
    k(&["enter"], Act::Enter, "Copy the selection"),
    k(&["pageup"], Act::Page(true), "A page up"),
    k(&["pagedown"], Act::Page(false), "A page down"),
    k(&["up"], Act::Move(ViMotion::Up), "Up"),
    k(&["down"], Act::Move(ViMotion::Down), "Down"),
    k(&["left"], Act::Move(ViMotion::Left), "Left"),
    k(&["right"], Act::Move(ViMotion::Right), "Right"),
    k(&["home"], Act::Move(ViMotion::First), "Line start"),
    k(&["end"], Act::Move(ViMotion::Last), "Line end"),
];

/// Vi motions, by the character typed.
pub const MOVES: &[Row<Act>] = &[
    k(&["h"], Act::Move(ViMotion::Left), "Left"),
    k(&["j"], Act::Move(ViMotion::Down), "Down"),
    k(&["k"], Act::Move(ViMotion::Up), "Up"),
    k(&["l"], Act::Move(ViMotion::Right), "Right"),
    k(&["w"], Act::Move(ViMotion::SemanticRight), "Next word"),
    k(&["b"], Act::Move(ViMotion::SemanticLeft), "Previous word"),
    k(&["e"], Act::Move(ViMotion::SemanticRightEnd), "Word end"),
    k(&["W"], Act::Move(ViMotion::WordRight), "Next WORD"),
    k(&["B"], Act::Move(ViMotion::WordLeft), "Previous WORD"),
    k(&["E"], Act::Move(ViMotion::WordRightEnd), "WORD end"),
    k(&["0"], Act::Move(ViMotion::First), "Line start"),
    k(&["$"], Act::Move(ViMotion::Last), "Line end"),
    k(
        &["^"],
        Act::Move(ViMotion::FirstOccupied),
        "First non-blank",
    ),
    k(&["H"], Act::Move(ViMotion::High), "Top of the screen"),
    k(&["M"], Act::Move(ViMotion::Middle), "Middle of the screen"),
    k(&["L"], Act::Move(ViMotion::Low), "Bottom of the screen"),
    k(
        &["{"],
        Act::Move(ViMotion::ParagraphUp),
        "Previous paragraph",
    ),
    k(&["}"], Act::Move(ViMotion::ParagraphDown), "Next paragraph"),
    k(&["%"], Act::Move(ViMotion::Bracket), "Matching bracket"),
];

/// Commands, by the character typed (`gg` a sequence).
pub const COMMANDS: &[Row<Act>] = &[
    k(&["q"], Act::Leave, "Leave"),
    k(&["gg"], Act::Top, "To the top"),
    k(&["G"], Act::Bottom, "To the bottom"),
    k(&["v"], Act::Select(SelectionType::Simple), "Select"),
    k(&["V"], Act::Select(SelectionType::Lines), "Select lines"),
    k(
        &["y", "Y"],
        Act::Yank,
        "Copy the selection (or the line) and leave",
    ),
    k(&["/"], Act::Search(true), "Search forward"),
    k(&["?"], Act::Search(false), "Search back"),
    k(&["n"], Act::Next(true), "Next match"),
    k(&["N"], Act::Next(false), "Previous match"),
];

/// The terminal's keys for the keys panel.
pub fn groups() -> Vec<Group> {
    let pre = super::prefix_keys::group(prefix::config());
    let mut copy = group("Copy mode", NAMED);
    copy.1.extend(group("", CTRL).1);
    vec![
        group("Terminal", LIVE),
        pre,
        copy,
        group("Copy mode: moves", MOVES),
        group("Copy mode: commands", COMMANDS),
    ]
}

#[cfg(test)]
#[path = "keymap_tests.rs"]
mod tests;
