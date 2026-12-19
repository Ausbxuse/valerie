//! What a terminal column tells the shell: `valerie cd`, a file for a viewer, and what an editor over it asks and writes.

use std::os::unix::net::UnixStream;

use gpui::Entity;

use super::host::TermHost;
use crate::editor::asks::Ask;
use crate::editor::view::EditorView;
use crate::files::view::OpenFile;

/// `valerie cd [DIR]` from this terminal: the shell makes DIR its window's folder (none: tells
/// it) and answers on `conn` with `done_json(0, Some(folder))`, or refuses.
pub struct CdAsked {
    pub dir: Option<String>,
    pub conn: UnixStream,
}

impl gpui::EventEmitter<CdAsked> for TermHost {}

/// A PDF, picture or video reached through a takeover (`nvim f.pdf`, the files pane's Enter): the
/// shell opens it in a viewer column, as iter-864's nvim showed it in its viewer.
impl gpui::EventEmitter<OpenFile> for TermHost {}

/// What an editor over the terminal asks of the shell: the picker, the agent's composer, a link…
pub struct Asked(pub Entity<EditorView>, pub Ask);

impl gpui::EventEmitter<Asked> for TermHost {}

/// An editor over the terminal wrote this file.
pub struct Written(pub String);

impl gpui::EventEmitter<Written> for TermHost {}
