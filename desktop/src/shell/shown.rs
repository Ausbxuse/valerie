//! Who the shown window is: its agent, or for a window made without one (`Alt-Enter`) nobody,
//! named after its folder (iter-864 deskmade.rs `new_window_name`); the focused terminal's folder.

use gpui::App;
use valerie_proto::Agent;

use super::view::Shell;
use crate::term::link;

impl Shell {
    /// The shown window's agent (ended, its conversation kept); none in a window made without one.
    pub(super) fn shown_agent<'a>(&self, cx: &'a App) -> Option<&'a Agent> {
        if self.desks.dir().is_some() {
            return None;
        }
        let state = self.agents.read(cx).state();
        state.preview_agent().or(state.ended.as_ref())
    }

    /// The focused terminal's current folder, asked of its tmux now.
    pub(super) fn focused_term_dir(&self) -> Option<String> {
        let focused = self.strip.focused();
        let (_, n) = self.terms.iter().find(|(id, _)| *id == focused)?;
        link::pane_says(link::SERVER, &format!("term-{n}"), "#{pane_current_path}")
    }

    /// The shown window's name: its agent's, else its folder's last part.
    pub(super) fn window_name(&self, cx: &App) -> String {
        if let Some(name) = &self.desks.list()[self.desks.at()].name {
            return name.clone();
        }
        match self.desks.dir() {
            Some(dir) => folder_name(dir),
            None => self
                .shown_agent(cx)
                .map(|a| a.name.clone())
                .unwrap_or_default(),
        }
    }
}

/// A folder's last part ("~/src/valerie" → "valerie"); the path itself when it has none ("~").
pub fn folder_name(dir: &str) -> String {
    let trimmed = dir.trim_end_matches('/');
    match trimmed.rsplit('/').next() {
        Some(last) if !last.is_empty() => last.to_owned(),
        _ => dir.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::folder_name;

    #[test]
    fn a_folder_is_named_by_its_last_part() {
        for (dir, want) in [
            ("/home/u/src/valerie", "valerie"),
            ("~/src/x/", "x"),
            ("~", "~"),
            ("/", "/"),
        ] {
            assert_eq!(folder_name(dir), want, "{dir}");
        }
    }
}
