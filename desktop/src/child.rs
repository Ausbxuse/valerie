//! Programs the app starts that must end with it (a video's mpv, ffmpeg's decoders, a monitor):
//! the kernel sends them SIGTERM when the thread that started them, and so the app, is gone.

use std::os::unix::process::CommandExt;
use std::process::Command;

/// `cmd`'s process gets SIGTERM when the starting thread exits (`PR_SET_PDEATHSIG`); start it from
/// a thread that lives as long as the app (the UI thread, or one of its own).
pub fn dies_with_app(cmd: &mut Command) -> &mut Command {
    // SAFETY: prctl is async-signal-safe and touches no memory of the parent.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        })
    }
}
