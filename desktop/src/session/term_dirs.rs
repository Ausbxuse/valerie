//! Each terminal column's folder (iter-864's cwds beside the layout): `term-dirs.json` beside the
//! session, written with it, so after a reboot (its tmux sessions gone) a terminal is made again
//! where it last was rather than in its window's folder.

use std::collections::BTreeMap;
use std::path::PathBuf;

/// Folders by the column's tmux session ("term-3").
pub type TermDirs = BTreeMap<String, String>;

fn path() -> PathBuf {
    super::store::path().with_file_name("term-dirs.json")
}

pub fn load() -> TermDirs {
    let text = std::fs::read_to_string(path()).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn to_json(dirs: &TermDirs) -> String {
    serde_json::to_string_pretty(dirs).expect("a map of strings")
}

pub fn save(text: &str) -> std::io::Result<()> {
    super::store::write(&path(), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dirs_round_trip() {
        let dirs = TermDirs::from([("term-3".into(), "/home/u/src/a b".into())]);
        assert_eq!(
            serde_json::from_str::<TermDirs>(&to_json(&dirs)).unwrap(),
            dirs
        );
    }
}
