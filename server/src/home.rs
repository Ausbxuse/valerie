//! The server's home folder (`$HOME`), where the user's per-machine files live: Syncthing's
//! config, the published app releases.

use std::path::PathBuf;

pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}
