//! Replaces this process with the installed build: the same path, arguments and environment
//! (`exec`, so the pid and the terminal or launcher holding it stay).

use std::os::unix::process::CommandExt;
use std::path::Path;

/// Returns only when the exec failed (the error says why); on success the new build runs.
pub fn exec(exe: &Path) -> std::io::Error {
    std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .exec()
}
