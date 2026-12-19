//! The respawn supervisor (no gpui): an nvim that dies (crash, kill, ssh drop) comes back with its listed files and the shown one's cursor; a clean quit (`:qa`) closes the column (a terminal's `nvim` returns to its shell); more than three deaths within a minute stay down and say so until the user restarts it (Enter).

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use super::notes::Buffer;

/// Respawns allowed within [`WINDOW`].
pub const MAX: usize = 3;
pub const WINDOW: Duration = Duration::from_secs(60);

/// What the view does after nvim's exit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum After {
    Spawn,
    Close,
    /// Stay down, saying why.
    Down(String),
}

#[derive(Debug, Default)]
pub struct Supervisor {
    at: VecDeque<Instant>,
}

impl Supervisor {
    /// nvim ended (`clean`: status 0, the user's `:qa`).
    pub fn exited(&mut self, clean: bool, now: Instant) -> After {
        if clean {
            return After::Close;
        }
        while self
            .at
            .front()
            .is_some_and(|t| now.duration_since(*t) >= WINDOW)
        {
            self.at.pop_front();
        }
        if self.at.len() >= MAX {
            let why = format!("nvim died: restarted {MAX} times within a minute, not again");
            return After::Down(why);
        }
        self.at.push_back(now);
        After::Spawn
    }

    /// The user asked for a restart: the count starts again.
    pub fn restart(&mut self) {
        self.at.clear();
    }
}

/// What a new nvim opens: the listed files in buffer order (`--` then these), and the
/// `-c` commands showing the one that was shown with its cursor (line, 1-based column).
pub fn restore(
    buffers: &[Buffer],
    current: i64,
    cursor: (usize, usize),
) -> (Vec<String>, Vec<String>) {
    let files: Vec<&Buffer> = buffers
        .iter()
        .filter(|b| !b.path.is_empty() && !b.path.contains("://"))
        .collect();
    let mut cmds = Vec::new();
    let shown = files.iter().position(|b| b.nr == current);
    if let Some(i) = shown.filter(|i| *i > 0) {
        cmds.push(format!("silent! argument {}", i + 1));
    }
    if shown.is_some() && cursor.0 > 0 {
        cmds.push(format!(
            "silent! call cursor({}, {})",
            cursor.0,
            cursor.1.max(1)
        ));
    }
    (files.into_iter().map(|b| b.path.clone()).collect(), cmds)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_respawns_a_minute_then_gives_up() {
        let (mut s, t0) = (Supervisor::default(), Instant::now());
        let down = After::Down("nvim died: restarted 3 times within a minute, not again".into());
        let table = [
            (0, false, After::Spawn),
            (5, false, After::Spawn),
            (10, false, After::Spawn),
            (20, false, down.clone()),
            (59, false, down.clone()),
            (60, false, After::Spawn),
            (61, false, down),
            (62, true, After::Close),
        ];
        for (secs, clean, want) in table {
            let got = s.exited(clean, t0 + Duration::from_secs(secs));
            assert_eq!(got, want, "at {secs}s");
        }
        s.restart();
        assert_eq!(s.exited(false, t0 + Duration::from_secs(62)), After::Spawn);
    }

    #[test]
    fn check_restore() {
        let b = |nr, path: &str| Buffer {
            nr,
            path: path.into(),
            modified: false,
        };
        let bufs = [b(1, "/w/a.rs"), b(2, ""), b(3, "term://x"), b(4, "/w/b.md")];
        let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let table = [
            (1, (0, 0), s(&[])),
            (1, (7, 0), s(&["silent! call cursor(7, 1)"])),
            (
                4,
                (42, 3),
                s(&["silent! argument 2", "silent! call cursor(42, 3)"]),
            ),
            (9, (42, 3), s(&[])),
        ];
        for (current, cursor, cmds) in table {
            let got = restore(&bufs, current, cursor);
            assert_eq!(got, (s(&["/w/a.rs", "/w/b.md"]), cmds), "{current}");
        }
    }
}
