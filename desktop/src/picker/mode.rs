//! How the picker sheet opens (go to anything, the palette, a scope, a field) and what it tells the shell.

use super::item::{Item, Kind};
use super::winfield::Field;

/// How the sheet opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Everything, the query empty.
    Anything,
    /// `>` typed: the actions only (Backspace widens to everything).
    Palette,
    /// Alt-Shift-Enter: the machines a window's shells can run on.
    Hosts,
    /// `Space f a` in the conversation: the agents (`@`).
    Agents,
    /// `Space f f` / `Space f g` in the editor: the files (`/`), the grep (`*`).
    Files,
    Grep,
    /// `Space f r`: the recent files only, as the shell gives them.
    Recent,
    /// `Space i m`: the project's pictures, videos and papers; Enter embeds one in the note.
    Media,
    /// The shown window's name or folder, as a field (`winfield`).
    Field(Field),
    /// One kind's prefix typed: the editor's `Space b`, `Space /`, `Space o`, `Space f d`…
    Scope(Kind),
}

impl Mode {
    /// The scope an editor key names (leader.lua's `buffers`, pick.lua's `lines`…); else the files.
    pub fn scope(name: &str) -> Mode {
        match name {
            "agents" => Mode::Agents,
            "media" => Mode::Media,
            "buffers" => Mode::Scope(Kind::Buffer),
            "changes" => Mode::Scope(Kind::Change),
            "commits" => Mode::Scope(Kind::Commit),
            "branches" => Mode::Scope(Kind::Branch),
            "stashes" => Mode::Scope(Kind::Stash),
            _ => super::nvim::kind_of(name).map_or(Mode::Files, Mode::Scope),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum PickerEvent {
    /// Enter (or a double click) on a row; the sheet is done.
    Picked(Item),
    Quickfix(Vec<Item>),
    /// Esc, Ctrl-c, Alt-a or a click outside: the sheet is done.
    Dismiss,
    /// The query narrowed to one of the editor's scopes: its rows, asked of the window's editor
    /// by pick.lua's name (`lines`, `symbols`…).
    Want(&'static str),
}
