//! What sync keeps beside the vault in `.valkrie/`: each note version it handed out (the common
//! ancestor of a later two-sided edit), each device's last sync, and its writes: the replaced
//! note into the history first, a removal into the trash.

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::paths::is_text;
use crate::vault::{file::write_atomic, history, trash, HOME};

/// A file's hash and bytes; `None` when it doesn't exist.
pub type Content = Option<(String, Vec<u8>)>;

/// The blank Home.md both apps start from: one made on two sides merges from it.
const BLANK_HOME: &str = "## Todo\n\n## Thoughts\n\n";

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Device {
    pub last_sync: String,
    pub received: usize,
    pub sent: usize,
    pub conflicts: usize,
}

fn meta(root: &Path) -> PathBuf {
    root.join(".valkrie")
}

/// Writes `bytes` at `path`, making its folders.
pub fn write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    write_atomic(path, bytes)
}

/// Keeps a note version handed out, under its hash.
pub fn keep_blob(root: &Path, rel: &str, hash: &str, bytes: &[u8]) {
    let p = meta(root).join("blobs").join(hash);
    if is_text(rel) && !p.exists() {
        let _ = write(&p, bytes);
    }
}

/// The common ancestor of a two-sided edit: the version of hash `base`, or the blank Home.md
/// when both sides made one.
pub fn base_text(root: &Path, rel: &str, base: &Option<String>) -> Option<String> {
    match base {
        Some(h) if h.chars().all(|c| c.is_ascii_hexdigit()) => {
            std::fs::read_to_string(meta(root).join("blobs").join(h)).ok()
        }
        None if rel == HOME => Some(BLANK_HOME.to_string()),
        _ => None,
    }
}

pub fn devices(root: &Path) -> BTreeMap<String, Device> {
    let text = std::fs::read_to_string(meta(root).join("devices.json")).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn record_device(root: &Path, name: &str, device: Device) {
    let mut all = devices(root);
    all.insert(name.to_string(), device);
    let json = serde_json::to_vec_pretty(&all).expect("json");
    let _ = write(&meta(root).join("devices.json"), &json);
}

/// Writes `rel` as `content` says: the note it replaces kept in its history first; removed (on
/// another device) into the trash, never gone for good.
pub fn put(root: &Path, rel: &str, content: &Content) -> io::Result<()> {
    let p = root.join(rel);
    let Some((_, bytes)) = content else {
        return match trash::trash(root, rel) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    };
    if is_text(rel) {
        if let Ok(old) = std::fs::read(&p) {
            if &old != bytes {
                history::keep_as(root, rel, &old)?;
            }
        }
    }
    write(&p, bytes)
}
