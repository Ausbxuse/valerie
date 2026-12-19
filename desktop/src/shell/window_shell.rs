//! A window's own shell (iter-864: a window is its agent and a shell in the agent's directory,
//! half and half): given once, the first time the new window is shown with its agent alone; a
//! shell the user closed stays closed through switching, a restart into a new build and a reboot.

use gpui::{Context, Window};

use super::super::view::Shell;

/// Whether a window shown now gets its shell: made and not given one yet (`due`), its agent's
/// column alone in it.
fn gets_shell(due: bool, has_agent: bool, columns: usize) -> bool {
    due && has_agent && columns == 1
}

impl Shell {
    /// The shown window's shell, when it is due, the agent keeping focus. Due or not, it is
    /// never due again.
    pub(in crate::shell) fn window_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let due = std::mem::take(&mut self.shell_due);
        let has_agent = self.desks.list()[self.desks.at()].agent.is_some();
        if !gets_shell(due, has_agent, self.strip.ids().count()) {
            return;
        }
        self.new_terminal(window, cx);
        self.strip.set_widths(&[(0.5, false), (0.5, false)], 0);
        self.settle(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::gets_shell;
    use crate::session::model::{Col, Kind, Win};

    /// A new agent's window gets its shell once; closed, it stays closed when the window is
    /// shown again and after a restart (the session saved and read back).
    #[test]
    fn a_closed_shell_stays_closed() {
        let mut due = true;
        assert!(gets_shell(std::mem::take(&mut due), true, 1));
        // the user closes the terminal; switching away and back shows the agent alone
        assert!(!gets_shell(std::mem::take(&mut due), true, 1));
        let agent = Col {
            kind: Kind::Agent,
            share: 1.0,
            max: false,
        };
        let saved = Win {
            cols: vec![agent],
            shell_due: due,
            ..Win::default()
        };
        let back = Win::of(&saved.json()).unwrap();
        assert!(!gets_shell(back.shell_due, true, back.cols.len()));
    }

    /// A window made but never shown before a restart still gets its shell; one saved before
    /// windows kept this (an older file) was made long ago and doesn't.
    #[test]
    fn only_a_window_never_shown_gets_one_after_a_restart() {
        let fresh = Win {
            shell_due: true,
            ..Win::default()
        };
        assert!(Win::of(&fresh.json()).unwrap().shell_due);
        let mut old = Win::default().json();
        old.as_object_mut().unwrap().remove("shell_due");
        assert!(!Win::of(&old).unwrap().shell_due);
    }

    #[test]
    fn a_window_without_an_agent_or_with_columns_gets_none() {
        assert!(!gets_shell(true, false, 1));
        assert!(!gets_shell(true, true, 2));
    }
}
