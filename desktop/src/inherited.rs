//! Children a previous build left behind (a live update execs in place, `update/restart.rs`): its terminals' tmux and ssh clients, browser and nvim, which lost their pipes and end, are reaped at start so none stays a zombie.

use std::time::Duration;

/// How long the old children get to end by themselves before they are killed.
const GRACE: Duration = Duration::from_secs(5);
const STEP: Duration = Duration::from_millis(100);

/// Reaps every child this process has at start: none is this build's yet (called first in
/// `main`), so each was the replaced build's and nothing else waits for it. Asked to end (SIGTERM),
/// waited for off the UI thread, killed after `GRACE`.
pub fn reap() {
    let me = std::process::id() as i32;
    let pids = children(me);
    if pids.is_empty() {
        return;
    }
    for &pid in &pids {
        // SAFETY: plain syscall; `pid` is our own unreaped child, so it can't be another's.
        unsafe { libc::kill(pid, libc::SIGTERM) };
    }
    let _ = std::thread::Builder::new()
        .name("reap-inherited".into())
        .spawn(move || wait_all(pids));
}

/// Waits for each pid, killing those still running after `GRACE`.
fn wait_all(mut pids: Vec<i32>) {
    let mut left = GRACE;
    while !pids.is_empty() && !left.is_zero() {
        pids.retain(|&pid| !ended(pid, libc::WNOHANG));
        std::thread::sleep(STEP);
        left = left.saturating_sub(STEP);
    }
    for pid in pids {
        // SAFETY: as in `reap`: our own child, not yet reaped.
        unsafe { libc::kill(pid, libc::SIGKILL) };
        ended(pid, 0);
    }
}

/// Whether `pid` is reaped now (or not ours to wait for).
fn ended(pid: i32, flags: i32) -> bool {
    // SAFETY: waitpid on one pid with no status buffer.
    let r = unsafe { libc::waitpid(pid, std::ptr::null_mut(), flags) };
    r != 0
}

/// The pids whose parent is `me`, from /proc.
fn children(me: i32) -> Vec<i32> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let pid_of = |e: std::fs::DirEntry| e.file_name().to_str()?.parse::<i32>().ok();
    let parent = |pid: &i32| {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        parent_of(&stat)
    };
    dir.flatten()
        .filter_map(pid_of)
        .filter(|p| parent(p) == Some(me))
        .collect()
}

/// The parent pid in a `/proc/PID/stat` line: the field after the state, past the command
/// name's closing parenthesis (the name may hold spaces and parentheses itself).
pub fn parent_of(stat: &str) -> Option<i32> {
    let rest = &stat[stat.rfind(')')? + 1..];
    rest.split_whitespace().nth(1)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parent_after_the_name() {
        assert_eq!(parent_of("594945 (ssh) Z 594903 594945 0 0"), Some(594903));
        let odd = "7 (tmux: client) (x)) S 42 7 7 0 -1";
        assert_eq!(parent_of(odd), Some(42));
        assert_eq!(parent_of("garbage"), None);
    }

    #[test]
    fn a_left_child_is_reaped() {
        let child = std::process::Command::new("true").spawn().expect("true");
        let pid = child.id() as i32;
        std::mem::forget(child);
        let me = std::process::id() as i32;
        let found = (0..50).any(|_| {
            std::thread::sleep(STEP);
            children(me).contains(&pid)
        });
        assert!(found, "the child is listed");
        wait_all(vec![pid]);
        assert!(!children(me).contains(&pid), "no zombie left");
    }
}
