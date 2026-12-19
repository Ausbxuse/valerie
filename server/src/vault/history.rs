//! Notes' earlier versions, where valkrie's server and the phone keep them:
//! `.valkrie/history/<note>/<when it was replaced>.md`. A copy is kept before every write
//! (none is ever removed here); Home.md's are listed, each with what the next version changed.

use std::io;
use std::path::{Path, PathBuf};

use valerie_proto::vault::Version;

use super::model::split;
use super::words;
use super::HOME;

fn dir(root: &Path) -> PathBuf {
    root.join(".valkrie").join("history").join(HOME)
}

/// Keeps `old`, the text of Home.md about to be replaced.
pub fn keep(root: &Path, old: &[u8]) -> io::Result<()> {
    keep_as(root, HOME, old)
}

/// Keeps `old`, the text of note `rel` (from the vault's root) about to be replaced.
pub fn keep_as(root: &Path, rel: &str, old: &[u8]) -> io::Result<()> {
    let d = root.join(".valkrie").join("history").join(rel);
    std::fs::create_dir_all(&d)?;
    let stamp = chrono::Local::now().format("%Y-%m-%d %H%M%S").to_string();
    let mut path = d.join(format!("{stamp}.md"));
    let mut n = 2;
    while path.exists() {
        path = d.join(format!("{stamp} {n}.md"));
        n += 1;
    }
    super::file::write_atomic(&path, old)
}

/// The kept versions, newest first, each with what the version after it changed.
pub fn list(root: &Path, limit: usize) -> Vec<Version> {
    let Ok(entries) = std::fs::read_dir(dir(root)) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| !n.starts_with('.'))
        .collect();
    // Names start with the time, so they sort by it.
    names.sort_by(|a, b| b.cmp(a));
    names.truncate(limit);
    let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
    let mut newer = read(root.join(HOME));
    names
        .into_iter()
        .map(|name| {
            let text = read(dir(root).join(&name));
            let summary = summary(&text, &newer);
            newer = text;
            Version { name, summary }
        })
        .collect()
}

/// Version `name`'s text.
pub fn version(root: &Path, name: &str) -> io::Result<Vec<u8>> {
    if name.contains('/') || name.starts_with('.') {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not a version"));
    }
    std::fs::read(dir(root).join(name))
}

/// What changed from `old` to `new`, as valkrie's commits say it: one task change as
/// `ticked "Tea"`, several counted (`added 2, ticked 1`); "edited the list" for the rest.
pub fn summary(old: &str, new: &str) -> String {
    let (mut gone, mut came) = (split(old), split(new));
    for l in split(old) {
        if let Some(i) = came.iter().position(|c| *c == l) {
            came.remove(i);
            gone.remove(gone.iter().position(|g| *g == l).expect("an old line"));
        }
    }
    let mut said: Vec<(&str, String)> = Vec::new();
    for g in gone {
        let k = words::key(&g);
        let twin = came
            .iter()
            .position(|c| !k.is_empty() && words::key(c) == k);
        match (twin.map(|i| came.remove(i)), words::task(&g)) {
            (Some(c), Some(was)) => match words::task(&c) {
                Some(now) if now != was => said.push((if now { "ticked" } else { "unticked" }, c)),
                _ => said.push(("edited", c)),
            },
            (Some(_), None) => {}
            (None, Some(_)) => said.push(("removed", g)),
            (None, None) => {}
        }
    }
    let added = came.into_iter().filter(|c| words::task(c).is_some());
    said.extend(added.map(|c| ("added", c)));
    if let [(verb, line)] = &said[..] {
        return format!("{verb} {}", quote(line));
    }
    let counts: Vec<String> = ["added", "edited", "ticked", "unticked", "removed"]
        .iter()
        .filter_map(|v| {
            let n = said.iter().filter(|(d, _)| d == v).count();
            (n > 0).then(|| format!("{v} {n}"))
        })
        .collect();
    if counts.is_empty() {
        "edited the list".into()
    } else {
        counts.join(", ")
    }
}

/// `"Buy milk"`: a line's words, cut at 48 characters.
fn quote(line: &str) -> String {
    let k = words::key(line);
    let mut s: String = k.chars().take(48).collect();
    if k.chars().count() > 48 {
        s.push('…');
    }
    format!("\"{s}\"")
}

#[cfg(test)]
mod tests {
    use super::summary;

    #[test]
    fn what_a_version_changed() {
        let old = "- [ ] Tea\n- [ ] Milk\n- a thought\n";
        let cases = [
            ("- [x] Tea\n- [ ] Milk\n- a thought\n", "ticked \"Tea\""),
            ("- [ ] Tea\n- a thought\n", "removed \"Milk\""),
            (
                "- [ ] Tea\n- [ ] Milk\n- [ ] Bread\n- a thought\n",
                "added \"Bread\"",
            ),
            (
                "- [x] Tea\n- [ ] Oat milk\n- [ ] Bread\n- a thought\n",
                "added 2, ticked 1, removed 1",
            ),
            (
                "- [ ] Tea\n- [ ] Milk\n- another thought\n",
                "edited the list",
            ),
            ("- [ ] Milk\n- [ ] Tea\n- a thought\n", "edited the list"),
        ];
        for (new, want) in cases {
            assert_eq!(summary(old, new), want, "{new:?}");
        }
    }
}
