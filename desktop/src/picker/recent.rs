//! A recent list in the app's state folder (the files picked lately, the emoji typed): one entry per line, the last first, at most a cap long.

use std::path::PathBuf;

use crate::shim::setup::state_dir;

fn file(name: &str) -> PathBuf {
    state_dir().join(name)
}

/// List `name`'s entries, the last first.
pub fn read(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(file(name)).unwrap_or_default();
    text.lines()
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Puts `entry` first in list `name`, at most `cap` long.
pub fn push(name: &str, entry: &str, cap: usize) {
    let list = pushed(read(name), entry, cap);
    let text: String = list.iter().map(|e| format!("{e}\n")).collect();
    let path = file(name);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(path, text);
}

/// `list` with `entry` moved to the front, at most `cap` long.
fn pushed(mut list: Vec<String>, entry: &str, cap: usize) -> Vec<String> {
    list.retain(|e| e != entry);
    list.insert(0, entry.to_owned());
    list.truncate(cap);
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_moves_to_the_front_once_and_the_list_keeps_its_cap() {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            pushed(list(&["a", "b", "c"]), "b", 9),
            list(&["b", "a", "c"])
        );
        assert_eq!(
            pushed(list(&["a", "b", "c"]), "d", 3),
            list(&["d", "a", "b"])
        );
    }
}
