//! A folder's entries as the files column lists them: read from disk (blocking, run off the UI
//! thread), symlinks followed for the folder/file decision, and the row's linemode text.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::time::UNIX_EPOCH;

/// One name in a folder.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Entry {
    pub name: String,
    pub is_dir: bool,
    pub is_link: bool,
    /// A symlink's target as written (`show_symlink` draws `name -> target`).
    pub link_target: Option<String>,
    /// A symlink whose target cannot be reached: drawn in red and never opened.
    pub broken: bool,
    pub size: u64,
    /// Unix mode bits (the permissions linemode).
    pub mode: u32,
    /// Seconds since the epoch (0 when unknown).
    pub mtime: i64,
}

impl Entry {
    pub fn hidden(&self) -> bool {
        self.name.starts_with('.')
    }
}

/// A folder's entries, or why it could not be read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Listing {
    pub entries: Vec<Entry>,
    pub error: Option<String>,
}

/// Lists `dir` (blocking).
pub fn read_dir(dir: &Path) -> Listing {
    let rd = match fs::read_dir(dir) {
        Ok(rd) => rd,
        Err(e) => {
            return Listing {
                entries: Vec::new(),
                error: Some(e.to_string()),
            };
        }
    };
    let entries = rd.flatten().map(|e| entry(&e.path())).collect();
    Listing {
        entries,
        error: None,
    }
}

fn entry(path: &Path) -> Entry {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let own = fs::symlink_metadata(path).ok();
    let is_link = own.as_ref().is_some_and(|m| m.file_type().is_symlink());
    let target = fs::metadata(path).ok();
    let broken = is_link && target.is_none();
    let meta = target.or(own);
    let mtime = meta
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64);
    Entry {
        name: name.into_owned(),
        is_dir: !broken && meta.as_ref().is_some_and(|m| m.is_dir()),
        is_link,
        link_target: is_link
            .then(|| fs::read_link(path).ok())
            .flatten()
            .map(|t| t.to_string_lossy().into_owned()),
        broken,
        size: meta.as_ref().map_or(0, |m| m.len()),
        mode: meta.as_ref().map_or(0, |m| m.permissions().mode()),
        mtime,
    }
}

/// "3.4 KB" style sizes.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut u = 0;
    while v >= 1024.0 && u < UNITS.len() - 1 {
        v /= 1024.0;
        u += 1;
    }
    if u == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[u])
    }
}

/// yazi's `mtime` linemode: `Nov 29 06:01` this year, `Mar 02  2024` before.
pub fn mtime_label(secs: i64, now: i64) -> String {
    use chrono::{Datelike, Local, TimeZone};
    let at = |s| Local.timestamp_opt(s, 0).single();
    match (secs > 0).then(|| (at(secs), at(now))) {
        Some((Some(t), Some(n))) if t.year() == n.year() => t.format("%b %d %H:%M").to_string(),
        Some((Some(t), _)) => t.format("%b %d  %Y").to_string(),
        _ => String::new(),
    }
}

/// `-rwxr-xr-x` / `drwx------` / `lrwxrwxrwx` (yazi's `permissions` linemode).
pub fn perm_string(mode: u32, is_dir: bool, is_link: bool) -> String {
    let mut s = String::with_capacity(10);
    s.push(if is_link {
        'l'
    } else if is_dir {
        'd'
    } else {
        '-'
    });
    for shift in [6, 3, 0] {
        let b = (mode >> shift) & 7;
        s.push(if b & 4 != 0 { 'r' } else { '-' });
        s.push(if b & 2 != 0 { 'w' } else { '-' });
        s.push(if b & 1 != 0 { 'x' } else { '-' });
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(3482), "3.4 KB");
        assert_eq!(perm_string(0o755, true, false), "drwxr-xr-x");
        assert_eq!(perm_string(0o644, false, true), "lrw-r--r--");
        assert_eq!(mtime_label(0, 1), "");
    }

    #[test]
    fn reads_folders_files_and_broken_links() {
        let dir = std::env::temp_dir().join(format!("valerie-files-ls-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("sub")).unwrap();
        fs::write(dir.join("a.txt"), "hello").unwrap();
        std::os::unix::fs::symlink("gone", dir.join("dead")).unwrap();
        let mut got = read_dir(&dir).entries;
        got.sort_by(|a, b| a.name.cmp(&b.name));
        let shape: Vec<_> = got.iter().map(|e| (&*e.name, e.is_dir, e.broken)).collect();
        assert_eq!(
            shape,
            [
                ("a.txt", false, false),
                ("dead", false, true),
                ("sub", true, false)
            ]
        );
        assert_eq!(got[0].size, 5);
        assert!(read_dir(&dir.join("nope")).error.is_some());
        fs::remove_dir_all(&dir).unwrap();
    }
}
