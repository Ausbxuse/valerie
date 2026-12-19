//! The local Nix package owns a private server for the lifetime of the desktop.

use std::io::{self, BufRead, BufReader};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

const SERVER: Option<&str> = option_env!("VALERIE_BUILD_LOCAL_SERVER");

/// glibc has already captured the wrapper's driver search path. Keep it out of the
/// server, terminal shells, agents and other child processes.
pub fn restore_loader_path() {
    use std::env;
    if SERVER.is_some()
        && let Some(path) = env::var_os("VALERIE_RESTORE_LD_PATH")
    {
        // SAFETY: first call in main, before any threads or environment readers.
        unsafe {
            env::remove_var("VALERIE_RESTORE_LD_PATH");
            if path.is_empty() {
                env::remove_var("LD_LIBRARY_PATH");
            } else {
                env::set_var("LD_LIBRARY_PATH", path);
            }
        }
    }
}

/// An explicit hub opts back in to the normal network client.
pub fn enabled() -> bool {
    SERVER.is_some() && crate::connections::settings().hub.is_none()
}

/// Called on the main thread so the server's parent-death signal follows the app.
/// CLI commands that use the API also start here, while help and setup stay offline.
pub fn endpoint() -> &'static str {
    static ADDRESS: OnceLock<String> = OnceLock::new();
    ADDRESS.get_or_init(|| {
        launch(SERVER.expect("bundled server")).unwrap_or_else(|error| {
            eprintln!("valerie: cannot start the local server: {error}");
            std::process::exit(1)
        })
    })
}

fn launch(server: &str) -> io::Result<String> {
    let mut cmd = Command::new(server);
    cmd.arg("--local")
        .env("TOKIO_WORKER_THREADS", "2")
        .stdin(Stdio::null())
        .stdout(Stdio::piped());
    let mut child = crate::child::dies_with_app(&mut cmd).spawn()?;
    let mut line = String::new();
    BufReader::new(child.stdout.take().expect("pipe")).read_line(&mut line)?;
    if !line.starts_with("http://127.0.0.1:") {
        return Err(io::Error::other("missing loopback address"));
    }
    std::thread::spawn(move || {
        if let Ok(status) = child.wait() {
            eprintln!("valerie: local server stopped: {status}");
        }
    });
    Ok(line.trim_end().to_owned())
}
