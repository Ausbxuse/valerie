//! When a process started, in seconds since the epoch (`/proc/<pid>/stat`'s start ticks after the boot time).

/// Process `pid`'s start, in seconds since the epoch; None when it is gone.
pub fn started(pid: u32) -> Option<u64> {
    Some(boot_time() + started_ticks(pid)? / clock_ticks())
}

/// The process's start, in clock ticks after boot (`/proc/<pid>/stat`'s 22nd field).
fn started_ticks(pid: u32) -> Option<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    let after = &stat[stat.rfind(')')? + 2..];
    after.split(' ').nth(19)?.parse().ok()
}

fn boot_time() -> u64 {
    let stat = std::fs::read_to_string("/proc/stat").unwrap_or_default();
    let btime = stat.lines().find_map(|l| l.strip_prefix("btime "));
    btime.and_then(|b| b.trim().parse().ok()).unwrap_or(0)
}

fn clock_ticks() -> u64 {
    // SAFETY: sysconf only reads a system constant.
    let ticks = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    u64::try_from(ticks).ok().filter(|&t| t > 0).unwrap_or(100)
}

#[cfg(test)]
mod tests {
    #[test]
    fn this_process_started_before_now_and_after_boot() {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let at = super::started(std::process::id()).unwrap_or(0);
        assert!(
            at > super::boot_time() && at <= now,
            "{at} not within boot..now"
        );
        assert_eq!(
            super::started(u32::MAX),
            None,
            "a gone process has no start"
        );
    }
}
