//! What a terminal's header says of its shown pane (the program, the folder and, here, the folder's git state, followed while shown), and its alerts (iter-864 row 38: a program rang the bell, or a command that ran 10 s or more gave way to the shell), which mark its window in the rail.

use std::time::{Duration, Instant};

use gpui::{Context, EventEmitter, Task};

use super::view::TermView;
use crate::git::status::GitStatus;
use crate::git::watch::{self, Watch};

/// How long a command runs before its end is worth a mark: VALERIE_TERM_LONG_COMMAND, else
/// config.toml's `[terminal] long_command` (seconds, 10 by default); 0: only bells.
fn long() -> Option<Duration> {
    let env = std::env::var("VALERIE_TERM_LONG_COMMAND").ok();
    let secs = env.and_then(|v| v.trim().parse::<f32>().ok());
    let secs = secs.or_else(|| crate::config::number("terminal", "long_command"));
    let secs = secs.unwrap_or(10.0).clamp(0.0, 3600.0);
    (secs > 0.0).then(|| Duration::from_secs_f32(secs))
}

/// A program rang the bell, or a command that ran `long()` or more finished, in this terminal.
pub struct Alert;

impl EventEmitter<Alert> for TermView {}

/// What the header says of the shown pane.
#[derive(Default)]
pub(super) struct Here {
    /// The machine the pane is on, when not this one.
    pub(super) host: Option<String>,
    pub(super) program: String,
    pub(super) dir: String,
    git: Option<GitStatus>,
    _watch: Option<(Watch, Task<()>)>,
    /// When the running program (not a shell) started.
    busy: Option<Instant>,
}

impl TermView {
    /// The shown pane's program, folder and that folder's git state (branch, counts).
    pub fn here(&self) -> (&str, &str, Option<&GitStatus>) {
        let h = &self.here;
        (&h.program, &h.dir, h.git.as_ref())
    }

    /// How long the running command has run, in iter-864's words ("5s", "1m12s", "2h05m"), from
    /// 2 s on; nothing at a shell. The header is redrawn with the status bar's readings (each
    /// second), so it counts up without a timer of its own.
    pub fn running(&self) -> Option<String> {
        self.here.busy.and_then(|t| run_time(t.elapsed()))
    }

    /// The pane runs `program` in `dir`; a new folder's repository is followed from now on.
    pub(super) fn moved(&mut self, program: String, dir: String, cx: &mut Context<Self>) {
        let now = Instant::now();
        let (busy, long) = turn(&self.here.program, &program, self.here.busy, now);
        self.here.busy = busy;
        if long {
            cx.emit(Alert);
        }
        self.here.program = program;
        if self.here.dir == dir {
            return;
        }
        if self.here.host.is_some() {
            self.here.dir = dir;
            return;
        }
        let (watch, rx) = watch::watch(&dir);
        self.here.dir = dir;
        self.here.git = None;
        self.here._watch = watch.map(|w| {
            let feed = crate::feed::feed(rx, cx, |v: &mut Self, git, cx| {
                v.here.git = Some(git);
                cx.notify();
            });
            (w, feed)
        });
    }
}

/// iter-864's bbar3 `run_time`: a running command's time from 2 s.
fn run_time(d: Duration) -> Option<String> {
    let s = d.as_secs();
    (s >= 2).then(|| match s {
        0..60 => format!("{s}s"),
        60..3600 => format!("{}m{:02}s", s / 60, s % 60),
        _ => format!("{}h{:02}m", s / 3600, s % 3600 / 60),
    })
}

/// Shells as tmux's `pane_current_command` names them (a login shell may be `-zsh`).
pub fn is_shell(cmd: &str) -> bool {
    let shells = [
        "zsh", "bash", "fish", "sh", "dash", "ksh", "tcsh", "nu", "xonsh", "elvish",
    ];
    shells.contains(&cmd.trim_start_matches('-'))
}

/// A program change from `old` to `new` at `now`: when the running command started (`busy`,
/// none at a shell) and whether a long one just ended.
pub fn turn(old: &str, new: &str, busy: Option<Instant>, now: Instant) -> (Option<Instant>, bool) {
    match (is_shell(new), busy) {
        (true, Some(t)) => (None, long().is_some_and(|l| now.duration_since(t) >= l)),
        (true, None) => (None, false),
        (false, b) if b.is_none() || is_shell(old) || old.is_empty() => (Some(now), false),
        (false, b) => (b, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_command_ending_at_the_prompt_marks() {
        let t0 = Instant::now();
        let at = |s| t0 + Duration::from_secs(s);
        let (busy, long) = turn("zsh", "cargo", None, at(0));
        assert_eq!((busy, long), (Some(at(0)), false));
        assert_eq!(turn("cargo", "rustc", busy, at(5)), (busy, false));
        assert_eq!(turn("rustc", "-zsh", busy, at(12)), (None, true));
        assert_eq!(turn("sleep", "zsh", Some(at(0)), at(3)), (None, false));
        assert_eq!(turn("zsh", "zsh", None, at(30)), (None, false));
        assert!(is_shell("-zsh") && is_shell("bash") && !is_shell("nvim"));
    }

    #[test]
    fn a_running_command_s_time_in_iter_864_s_words() {
        let at = |s| run_time(Duration::from_secs(s));
        assert_eq!(at(1), None);
        assert_eq!(at(5).as_deref(), Some("5s"));
        assert_eq!(at(72).as_deref(), Some("1m12s"));
        assert_eq!(at(7500).as_deref(), Some("2h05m"));
    }
}
