//! The vault's `.trash/` folder, the one Obsidian uses: whatever sync removes lands there, with
//! where it came from; it is listed and put back, and only the phone's Trash screen deletes.

use std::io;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};
use valerie_proto::sync::TrashItem;

use super::file::{move_to, write_atomic};

/// Where each trashed file came from and when, beside them.
const INDEX: &str = ".valkrie-index.json";

fn dir(root: &Path) -> PathBuf {
    root.join(".trash")
}

fn index(root: &Path) -> Map<String, Value> {
    let bytes = std::fs::read(dir(root).join(INDEX)).unwrap_or_default();
    serde_json::from_slice(&bytes).unwrap_or_default()
}

fn save(root: &Path, idx: &Map<String, Value>) -> io::Result<()> {
    let bytes = serde_json::to_vec_pretty(idx).expect("json");
    write_atomic(&dir(root).join(INDEX), &bytes)
}

/// `name` in `dir`, or "name 2.ext", "name 3.ext"… when it is taken.
fn free(dir: &Path, name: &str) -> String {
    (1..)
        .map(|n| match (n, name.rsplit_once('.')) {
            (1, _) => name.to_string(),
            (_, Some((s, e))) if !s.is_empty() => format!("{s} {n}.{e}"),
            _ => format!("{name} {n}"),
        })
        .find(|n| !dir.join(n).exists())
        .expect("a free name")
}

/// Moves `rel` (from the vault's root) into the trash; the name it got there.
pub fn trash(root: &Path, rel: &str) -> io::Result<String> {
    let src = root.join(rel);
    if !src.exists() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no such file"));
    }
    std::fs::create_dir_all(dir(root))?;
    let name = free(&dir(root), rel.rsplit('/').next().unwrap_or(rel));
    move_to(&src, &dir(root).join(&name))?;
    let mut idx = index(root);
    let at = chrono::Local::now().timestamp();
    idx.insert(name.clone(), json!({"from": rel, "at": at}));
    save(root, &idx)?;
    Ok(name)
}

/// What is in the trash, newest first.
pub fn list(root: &Path) -> Vec<TrashItem> {
    let idx = index(root);
    let Ok(entries) = std::fs::read_dir(dir(root)) else {
        return Vec::new();
    };
    let mut items: Vec<TrashItem> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with(".valkrie-"))
        .map(|name| {
            let meta = idx.get(&name);
            TrashItem {
                size: std::fs::metadata(dir(root).join(&name)).map_or(0, |m| m.len()),
                from: meta
                    .and_then(|m| m["from"].as_str())
                    .unwrap_or(&name)
                    .to_string(),
                at: meta.and_then(|m| m["at"].as_i64()).unwrap_or(0),
                name,
            }
        })
        .collect();
    items.sort_by_key(|t| std::cmp::Reverse(t.at));
    items
}

fn clean(name: &str) -> io::Result<&str> {
    let bad = name.is_empty()
        || name.contains(['/', '\\'])
        || name.starts_with(".valkrie-")
        || name == "."
        || name == "..";
    if bad {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "bad name"));
    }
    Ok(name)
}

/// Puts a trashed file back where it was (beside it when that path is taken); its path now.
pub fn restore(root: &Path, name: &str) -> io::Result<String> {
    let name = clean(name)?;
    let mut idx = index(root);
    let from = idx.get(name).and_then(|m| m["from"].as_str());
    let from = from
        .filter(|f| super::sync::paths::safe_path(f))
        .unwrap_or(name);
    let (folder, file) = from.rsplit_once('/').unwrap_or(("", from));
    let folder = root.join(folder);
    std::fs::create_dir_all(&folder)?;
    let dest = folder.join(free(&folder, file));
    move_to(&dir(root).join(name), &dest)?;
    idx.remove(name);
    save(root, &idx)?;
    Ok(dest
        .strip_prefix(root)
        .unwrap_or(&dest)
        .to_string_lossy()
        .into_owned())
}

/// Deletes for good: only the phone's Trash screen asks, after the user confirms.
pub fn delete(root: &Path, name: &str) -> io::Result<()> {
    let name = clean(name)?;
    std::fs::remove_file(dir(root).join(name))?;
    let mut idx = index(root);
    idx.remove(name);
    save(root, &idx)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trashed_files_are_listed_and_put_back_beside_a_new_one() {
        let root = std::env::temp_dir().join(format!("valerie-trash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Notes")).unwrap();
        std::fs::write(root.join("Notes/A.md"), "one").unwrap();
        assert_eq!(trash(&root, "Notes/A.md").unwrap(), "A.md");
        std::fs::write(root.join("Notes/A.md"), "two").unwrap();
        assert_eq!(trash(&root, "Notes/A.md").unwrap(), "A 2.md");
        let items = list(&root);
        assert_eq!(items.len(), 2);
        assert!(items.iter().all(|i| i.from == "Notes/A.md" && i.size == 3));
        std::fs::write(root.join("Notes/A.md"), "three").unwrap();
        assert_eq!(restore(&root, "A.md").unwrap(), "Notes/A 2.md");
        assert_eq!(
            std::fs::read_to_string(root.join("Notes/A 2.md")).unwrap(),
            "one"
        );
        assert!(restore(&root, "../x").is_err() && restore(&root, INDEX).is_err());
        assert_eq!(list(&root).len(), 1);
        std::fs::remove_dir_all(&root).ok();
    }
}
