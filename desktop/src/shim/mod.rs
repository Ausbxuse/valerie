//! Shell shims: in the app's terminals `nvim`/`vim`/`vi`/`yazi` are this binary, which opens the editor or the files pane in that terminal's place and waits for it, like the program would.

pub mod client;
pub mod events;
pub mod host;
pub mod plan;
pub mod setup;

/// The socket the app listens on, given to each terminal session.
pub const SOCK_ENV: &str = "VALERIE_OPEN_SOCK";
/// The shims' folder (first on PATH in the app's terminals).
pub const BIN_ENV: &str = "VALERIE_SHIM_BIN";
/// The names the binary answers to as a shim.
pub const NAMES: &[&str] = &["nvim", "vim", "vi", "yazi"];

/// At the start of `main`: under a shim's name the binary does the shim's work and exits.
pub fn run_if_shim() {
    if let Some(status) = client::run() {
        std::process::exit(status);
    }
}
