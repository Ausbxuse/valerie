//! The session's file, `~/.local/state/valerie-new/session.json` (under `VALERIE_AGENT`'s own
//! folder when set, so test runs never touch the user's): read at start, written whole by a
//! temporary file and a rename, so a crash never leaves half a file.

use std::path::PathBuf;
use std::{fs, io};

use super::model::Session;

pub fn path() -> PathBuf {
    let home = std::env::var_os("HOME").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from);
    let mut dir = home.join(".local/state/valerie-new");
    if let Some(agent) = std::env::var_os("VALERIE_AGENT").filter(|a| !a.is_empty()) {
        dir.push(agent);
    }
    if crate::standalone::enabled() {
        dir.push("local");
    }
    dir.join("session.json")
}

/// The saved session and its text; None when missing, broken or of another version.
pub fn load() -> Option<(Session, String)> {
    let text = fs::read_to_string(path()).ok()?;
    Some((Session::from_json(&text)?, text))
}

pub fn save(text: &str) -> io::Result<()> {
    write(&path(), text)
}

/// Writes `text` at `path` whole (a temporary file and a rename).
pub fn write(path: &std::path::Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text)?;
    fs::rename(&tmp, path)
}
