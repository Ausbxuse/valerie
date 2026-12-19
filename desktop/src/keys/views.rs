//! Each view's own keys for the keys panel's "This view" tab: the tables each feature's key
//! handler dispatches from, collected (so the panel can't drift from the code).

use super::local::Group;

/// Which view's keys "This view" lists: the focused column's kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Agent,
    Terminal,
    Todo,
    Files,
    Browser,
    Editor,
    Viewer,
    Review,
    Empty,
}

impl View {
    /// The header's word after "Keys ·".
    pub fn name(self) -> &'static str {
        match self {
            View::Agent => "agent view",
            View::Terminal => "terminal",
            View::Todo => "todos",
            View::Files => "files",
            View::Browser => "browser",
            View::Editor => "editor",
            View::Viewer => "viewer",
            View::Review => "review",
            View::Empty => "empty window",
        }
    }

    /// Its keys, from the tables its handlers dispatch from.
    pub fn groups(self) -> Vec<Group> {
        match self {
            View::Agent => crate::agents::keys::groups(),
            View::Terminal => crate::term::keymap::groups(),
            View::Todo => crate::todo::keymap::groups(),
            View::Files => crate::files::nav::groups(),
            View::Browser => crate::browser::groups(),
            View::Editor => crate::editor::keys::groups(),
            View::Viewer => Vec::new(),
            View::Review => crate::review::keys::groups(),
            View::Empty => crate::empty::keys::groups(),
        }
    }
}
