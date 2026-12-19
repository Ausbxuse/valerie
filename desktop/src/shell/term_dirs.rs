//! Restore after a reboot (iter-864's terminal cwds): each terminal column's folder, read off its
//! view, saved beside the session; a restored terminal whose tmux session is gone is made again
//! there, not in its window's folder.

use std::path::Path;

use gpui::{App, AppContext as _, Context};

use super::view::Shell;
use crate::session::term_dirs::{self, TermDirs};

impl Shell {
    /// Every open terminal column's folder now, by its tmux session.
    fn term_dirs_now(&self, cx: &App) -> TermDirs {
        let parked = self.desks.list().iter().flat_map(|d| d.park.terms.iter());
        let all = self.terms.iter().chain(parked);
        all.filter_map(|(_, n)| {
            let name = format!("term-{n}");
            let term = crate::shim::host::term(&name, cx)?;
            let dir = term.read(cx).here().1.to_string();
            (!dir.is_empty()).then_some((name, dir))
        })
        .collect()
    }

    /// Saves the terminals' folders when they changed since the last save (`now`: on this
    /// thread, the app is about to exec a new build).
    pub(super) fn save_term_dirs(&mut self, now: bool, cx: &mut Context<Self>) {
        let mut dirs = self.saver.term_dirs.clone();
        dirs.extend(self.term_dirs_now(cx));
        let text = term_dirs::to_json(&dirs);
        if text == self.saver.dirs_saved {
            return;
        }
        self.saver.term_dirs = dirs;
        self.saver.dirs_saved = text.clone();
        if now {
            let _ = term_dirs::save(&text);
        } else {
            cx.background_spawn(async move { term_dirs::save(&text) })
                .detach();
        }
    }

    /// Where the saved terminal `name` is made again if its tmux session is gone: its last
    /// folder, when it still is one (on another machine, as saved).
    pub(super) fn restore_dir(&self, name: &str, cx: &App) -> Option<String> {
        let dir = self.saver.term_dirs.get(name)?;
        let here = self.window_host(cx).is_none();
        (!here || Path::new(dir).is_dir()).then(|| dir.clone())
    }
}
