//! Which vault files sync and how they travel: the kinds a device may write, safe paths, the
//! files on disk, hashes, text or base64, and where a conflict copy goes.

use std::path::Path;

use base64::Engine;
use sha2::{Digest, Sha256};

/// Voice jots recorded on the phone.
const AUDIO: &[&str] = &["m4a", "aac", "ogg", "opus", "mp3", "wav"];
const IMAGES: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "svg"];
/// Others: drawings, papers and their reading state, fonts for the phone's Appearance.
const OTHER: &[&str] = &["md", "valkrie", "times", "pdf", "ttf", "otf"];
/// A note of this many bytes or more cut to under a fifth of itself is more likely a blank save
/// than meant: sync keeps the note and sets the new version aside.
const GUT_MIN: usize = 400;

pub fn is_synced(name: &str) -> bool {
    let ext = name.rsplit_once('.').map(|(_, e)| e.to_lowercase());
    let ext = ext.as_deref().unwrap_or_default();
    [AUDIO, IMAGES, OTHER].iter().any(|k| k.contains(&ext)) || name.ends_with(".paper.json")
}

pub fn is_text(path: &str) -> bool {
    let p = path.to_lowercase();
    p.ends_with(".md") || p.ends_with(".times")
}

/// Only plain relative paths of synced kinds, never hidden or outside the vault.
pub fn safe_path(p: &str) -> bool {
    !p.is_empty()
        && !p.starts_with('/')
        && !p.contains('\\')
        && is_synced(p)
        && p.split('/')
            .all(|c| !c.is_empty() && !c.starts_with('.') && c != "..")
}

pub fn hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Bytes as they travel: text for notes, base64 otherwise.
pub fn encode(path: &str, bytes: &[u8]) -> (String, bool) {
    match std::str::from_utf8(bytes) {
        Ok(s) if is_text(path) => (s.to_string(), false),
        _ => (
            base64::engine::general_purpose::STANDARD.encode(bytes),
            true,
        ),
    }
}

pub fn decode(content: &str, b64: bool) -> Result<Vec<u8>, String> {
    if !b64 {
        return Ok(content.as_bytes().to_vec());
    }
    let engine = base64::engine::general_purpose::STANDARD;
    engine.decode(content).map_err(|e| e.to_string())
}

pub fn gutted(path: &str, new: &[u8], old: &[u8]) -> bool {
    is_text(path) && !path.ends_with(".times") && old.len() >= GUT_MIN && new.len() * 5 < old.len()
}

/// Every synced file, from the root, hidden folders and links left out (a link to a folder
/// above would list the vault again, one outside would let sync write there).
pub fn synced_files(root: &Path) -> Vec<String> {
    fn walk(dir: &Path, rel: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(kind) = e.file_type() else { continue };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let path = if rel.is_empty() {
                name.clone()
            } else {
                format!("{rel}/{name}")
            };
            if kind.is_dir() {
                walk(&e.path(), &path, out);
            } else if is_synced(&name) {
                out.push(path);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, "", &mut out);
    out
}

/// Whether `rel` goes through a link (a folder on the way, or the file itself).
pub fn through_link(root: &Path, rel: &str) -> bool {
    let mut p = root.to_path_buf();
    rel.split('/').any(|c| {
        p.push(c);
        std::fs::symlink_metadata(&p).is_ok_and(|m| m.file_type().is_symlink())
    })
}

/// Where the device's side of a conflict is kept: beside the file, named so sync still carries
/// it ("X.paper.json" keeps its whole ending), short enough for any disk, not yet taken.
pub fn conflict_path(root: &Path, rel: &str, device: &str, stamp: &str) -> String {
    let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
    let cut = name
        .match_indices('.')
        .map(|(i, _)| i)
        .filter(|&i| i > 0)
        .rev()
        .find(|&i| is_synced(&format!("x{}", &name[i..])));
    let (stem, ext) = cut.map_or((name, ".md"), |i| (&name[..i], &name[i..]));
    let device: String = device
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '-')
        .take(40)
        .collect();
    let mut stem = stem.to_string();
    // A file name is at most 255 bytes; the temp file it's written through adds some.
    while stem.len() + ext.len() + device.len() + 40 > 220 && stem.pop().is_some() {}
    let dir = if dir.is_empty() {
        String::new()
    } else {
        format!("{dir}/")
    };
    (1..)
        .map(|n| {
            let mark = if n == 1 {
                String::new()
            } else {
                format!(" {n}")
            };
            format!("{dir}{stem} (conflict {device} {stamp}{mark}){ext}")
        })
        .find(|c| !root.join(c).exists())
        .expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_paths_and_kinds() {
        for bad in [
            "../etc/passwd.md",
            ".valkrie/x.md",
            "a/../b.md",
            "x.exe",
            "/a.md",
            "",
        ] {
            assert!(!safe_path(bad), "{bad}");
        }
        for good in [
            "Notes/ok.md",
            "Attachments/p.JPG",
            "R/x.paper.json",
            "Home.times",
        ] {
            assert!(safe_path(good), "{good}");
        }
        assert!(!is_synced("x.json"));
    }

    #[test]
    fn a_conflict_copy_is_one_sync_carries() {
        let root = Path::new("/nonexistent-valerie-vault");
        let cp = conflict_path(
            root,
            "R/Attention.paper.json",
            "../../fold8",
            "2026-12-15 0200",
        );
        assert_eq!(
            cp,
            "R/Attention (conflict fold8 2026-12-15 0200).paper.json"
        );
        let long = format!("Notes/{}.md", "很长的名字".repeat(30));
        let cp = conflict_path(root, &long, "demo-phone", "2026-12-15 0200");
        let name = cp.rsplit('/').next().unwrap();
        assert!(
            name.len() <= 220 && cp.ends_with(").md") && safe_path(&cp),
            "{cp}"
        );
    }
}
