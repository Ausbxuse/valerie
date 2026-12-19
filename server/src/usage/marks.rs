//! The seen marks kept on disk, so a restarted server still knows which finished agents the
//! user hasn't opened: loaded at start, written (atomically) after every change.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use tokio::sync::watch;
use valerie_proto::Role;

use crate::agents::list::Session;

/// pid → when the user last opened that agent, in ms since the epoch.
pub type Marks = HashMap<u32, u64>;

/// `~/.local/state/valerie-server/seen.json` under this home.
pub fn file(home: &Path) -> PathBuf {
    home.join(".local/state/valerie-server/seen.json")
}

/// The marks saved last time; none when the file is missing or unreadable.
pub fn load(file: &Path) -> Marks {
    let text = std::fs::read_to_string(file).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

/// The marks for this list of sessions; true when they changed. An agent's mark stays while its
/// process lives (a session file caught mid-rewrite drops it from one list, and re-seeding it
/// would swallow the finish). An agent first seen with a conversation is news until opened, as
/// iter-864's green dot was until the window was visited; a fresh one counts as seen up to now.
pub fn sight(marks: &mut Marks, list: &[Session], alive: impl Fn(u32) -> bool) -> bool {
    let before = marks.len();
    marks.retain(|pid, _| list.iter().any(|s| s.pid == *pid) || alive(*pid));
    let mut changed = marks.len() != before;
    for s in list {
        marks.entry(s.pid).or_insert_with(|| {
            changed = true;
            let talked = s.last.iter().any(|m| m.role == Role::Assistant);
            if talked {
                0
            } else {
                s.status_updated_at
            }
        });
    }
    changed
}

/// Writes the marks out whenever they change, until the sender is gone.
pub async fn keep(mut marks: watch::Receiver<Marks>, file: PathBuf) {
    while marks.changed().await.is_ok() {
        let now = marks.borrow_and_update().clone();
        if let Err(e) = save(&file, &now) {
            eprintln!("valerie-server: can't save {}: {e}", file.display());
        }
    }
}

fn save(file: &Path, marks: &Marks) -> std::io::Result<()> {
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::vault::file::write_atomic(file, &serde_json::to_vec(marks)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(pid: u32, at: u64, talked: bool) -> Session {
        let said = valerie_proto::Message {
            role: Role::Assistant,
            ..Default::default()
        };
        Session {
            pid,
            session_id: String::new(),
            cwd: "/".into(),
            name: String::new(),
            status: "idle".into(),
            status_updated_at: at,
            tmux: String::new(),
            socket: String::new(),
            last: if talked { vec![said] } else { Vec::new() },
            shells: 0,
            runtime: Default::default(),
            rollout: None,
        }
    }

    #[test]
    fn first_sight_and_blips() {
        let list = [session(1, 50, true), session(2, 60, false)];
        let mut marks = Marks::from([(3, 9), (4, 9)]);
        // 3 still runs (its file was mid-rewrite), 4 has exited
        assert!(sight(&mut marks, &list, |pid| pid == 3));
        // 1 finished a turn before it was first seen: news; 2 never worked: seen
        assert_eq!(marks, Marks::from([(1, 0), (2, 60), (3, 9)]));
        assert!(!sight(&mut marks, &list, |_| true));
        // 1 drops out of one list while it runs: its mark (a visit at 70) stays
        marks.insert(1, 70);
        assert!(!sight(&mut marks, &list[1..], |_| true));
        assert_eq!(marks.get(&1), Some(&70));
    }

    #[test]
    fn marks_survive_a_save_and_load() {
        let dir = std::env::temp_dir().join(format!("valerie-marks-{}", std::process::id()));
        let path = file(&dir);
        assert_eq!(load(&path), Marks::new());
        let marks = Marks::from([(7, 1_700_000_000_000), (42, 5)]);
        save(&path, &marks).unwrap();
        assert_eq!(load(&path), marks);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
