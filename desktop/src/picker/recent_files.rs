//! The files picked lately, kept one per line in `~/.local/state/valerie/recent-files`: this
//! machine's list, and `Space f r`'s rows made from it and an nvim's own.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use super::item::{Go, Item, Kind};
use super::recent;
use crate::editor::asks::Recent;

const RECENT: usize = 100;
const RECENT_FILE: &str = "recent-files";

/// The files picked lately that still exist, the last first.
pub fn recent() -> Vec<PathBuf> {
    let list = recent::read(RECENT_FILE).into_iter().map(PathBuf::from);
    list.filter(|p| p.is_file()).collect()
}

/// The recent files a window lists: this machine's for a window here; none for a window on
/// another host (the list is this machine's, the paths would open there; as iter-864).
pub fn recent_in(host: Option<&str>) -> Vec<PathBuf> {
    match host {
        Some(_) => Vec::new(),
        None => recent(),
    }
}

/// `Space f r`'s rows (iter-864's `oldfiles`): an nvim's session's files, the app's own recent
/// ones (other editors', this machine's only), then those from before; the ones under nvim's
/// folder first, named from it.
pub fn recent_rows(r: Recent, host: Option<&str>) -> Vec<Item> {
    let ours = recent_in(host);
    rows_from(&r, ours.iter().map(|p| p.to_string_lossy().into_owned()))
}

fn rows_from(r: &Recent, ours: impl Iterator<Item = String>) -> Vec<Item> {
    let mut seen = HashSet::new();
    let all = r.session.iter().cloned().chain(ours);
    let all = all.chain(r.before.iter().cloned());
    let all: Vec<String> = all
        .filter(|f| *f != r.shown && seen.insert(f.clone()))
        .collect();
    let (here, there): (Vec<PathBuf>, Vec<PathBuf>) = all
        .into_iter()
        .map(PathBuf::from)
        .partition(|f| f.starts_with(&r.cwd));
    let named = |f: PathBuf| match f.strip_prefix(&r.cwd) {
        Ok(rel) => {
            let label = rel.to_string_lossy().into_owned();
            Item::new(Kind::File, label, String::new(), Go::File(f))
        }
        Err(_) => Item::recent(f),
    };
    here.into_iter().chain(there).map(named).collect()
}

/// Puts `path` first in the recent files (a commit's message and the like are no file of his).
pub fn remember(path: &Path) {
    if path.components().any(|c| c.as_os_str() == ".git") {
        return;
    }
    recent::push(RECENT_FILE, &path.to_string_lossy(), RECENT);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_on_another_host_lists_no_recent_files() {
        assert_eq!(recent_in(Some("hub1")), Vec::<PathBuf>::new());
        assert_eq!(recent_in(None), recent());
    }

    #[test]
    fn recent_rows_start_with_the_folders_own_each_file_once() {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let r = Recent {
            cwd: "/p".into(),
            session: list(&["/x/out.rs", "/p/a.rs"]),
            before: list(&["/p/old.rs", "/p/a.rs", "/p/now.rs"]),
            shown: "/p/now.rs".into(),
        };
        let rows = rows_from(&r, list(&["/p/src/b.rs"]).into_iter());
        let got: Vec<&str> = rows.iter().map(|i| i.label.as_str()).collect();
        assert_eq!(got, ["a.rs", "src/b.rs", "old.rs", "/x/out.rs"]);
        assert_eq!(rows[0].go, Go::File("/p/a.rs".into()));
    }
}
