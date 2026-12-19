//! The window's two fields on the picker sheet (iter-864 winrename.rs, windir.rs): rename (the query is the name, Enter applies) and change directory (rows: this window's folder, the other windows', zoxide's, `~/src/*/*` repositories; Tab puts the row in the query; Enter takes a typed `~` or absolute folder, else the row).

use std::path::Path;

use super::item::{Go, Item, Kind};
use super::state::Picker;

/// Which field the sheet is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Rename,
    /// `remote`: the window's shells run on another machine, so a typed folder isn't checked
    /// here (it is on its host).
    Dir {
        remote: bool,
    },
}

impl Field {
    /// The sheet's tag.
    pub fn word(self) -> &'static str {
        match self {
            Field::Rename => "rename window",
            Field::Dir { .. } => "directory",
        }
    }
}

/// The directory rows: each folder once, in the order given (`~/x` spelt out), with zoxide's and
/// the repositories after them on this machine only; the ones not on disk here dropped.
pub fn dir_items(first: &[String], remote: bool, home: &str) -> Vec<Item> {
    let mut all: Vec<String> = first.to_vec();
    if !remote {
        all.extend(zoxide());
        all.extend(repos(Path::new(home)));
    }
    let mut out: Vec<String> = Vec::new();
    for d in all.iter().filter_map(|d| expand(d, home)) {
        if !out.contains(&d) && (remote || Path::new(&d).is_dir()) {
            out.push(d);
        }
    }
    let row = |d: String| {
        Item::new(
            Kind::File,
            super::item::tilde(&d),
            String::new(),
            Go::Dir(d),
        )
    };
    out.into_iter().map(row).collect()
}

/// Enter: what the field gives, or nothing (an empty name, a typed path that is no folder).
pub fn enter(field: Field, p: &Picker, home: &str) -> Option<Item> {
    let q = p.query.trim();
    let item = |go: Go| Item::new(Kind::Action, q.to_string(), String::new(), go);
    match field {
        Field::Rename => (!q.is_empty()).then(|| item(Go::Rename(q.to_string()))),
        Field::Dir { remote } => match expand(q, home) {
            Some(d) if remote || Path::new(&d).is_dir() => Some(item(Go::Dir(d))),
            _ => p.selected().cloned(),
        },
    }
}

/// Tab: the selected folder as the query, with a `/` to go on typing.
pub fn tab(p: &Picker) -> Option<String> {
    match &p.selected()?.go {
        Go::Dir(d) => Some(format!("{}/", super::item::tilde(d).trim_end_matches('/'))),
        _ => None,
    }
}

/// `~` and `~/x` as `home`'s; an absolute path as it is; anything else: none.
pub fn expand(input: &str, home: &str) -> Option<String> {
    let s = input.trim();
    let abs = match s.strip_prefix('~') {
        Some("") => home.to_string(),
        Some(r) if r.starts_with('/') => format!("{}{r}", home.trim_end_matches('/')),
        Some(_) => return None,
        None if s.starts_with('/') => s.to_string(),
        None => return None,
    };
    let t = abs.trim_end_matches('/');
    Some(if t.is_empty() {
        "/".into()
    } else {
        t.to_string()
    })
}

/// `zoxide query -l` (most frecent first), when zoxide is installed.
fn zoxide() -> Vec<String> {
    let out = std::process::Command::new("zoxide")
        .args(["query", "-l"])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output();
    let Ok(o) = out else { return Vec::new() };
    let text = String::from_utf8_lossy(&o.stdout);
    text.lines().take(60).map(str::to_string).collect()
}

/// `~/src/*/*` that hold a `.git`.
fn repos(home: &Path) -> Vec<String> {
    let dirs = |p: &Path| -> Vec<std::path::PathBuf> {
        let Ok(rd) = std::fs::read_dir(p) else {
            return Vec::new();
        };
        let mut v: Vec<_> = rd.filter_map(Result::ok).map(|e| e.path()).collect();
        v.sort();
        v
    };
    let tops = dirs(&home.join("src"));
    let subs = tops.iter().flat_map(|t| dirs(t));
    let git = subs.filter(|p| p.join(".git").exists());
    git.map(|p| p.to_string_lossy().into_owned()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_paths_expand() {
        for (typed, want) in [
            ("~", Some("/h")),
            ("~/src/", Some("/h/src")),
            ("/tmp/", Some("/tmp")),
            ("/", Some("/")),
            ("src", None),
            ("~x", None),
        ] {
            assert_eq!(expand(typed, "/h").as_deref(), want, "{typed}");
        }
    }

    #[test]
    fn rename_takes_the_trimmed_query_and_never_an_empty_one() {
        let p = Picker::new(Vec::new(), "  notes ");
        let got = enter(Field::Rename, &p, "/h").map(|i| i.go);
        assert_eq!(got, Some(Go::Rename("notes".into())));
        assert_eq!(
            enter(Field::Rename, &Picker::new(Vec::new(), " "), "/h"),
            None
        );
    }

    #[test]
    fn dir_takes_a_typed_folder_else_the_row_and_tab_completes() {
        let rows = dir_items(
            &["/tmp".into(), "/tmp/".into(), "/nope-x".into()],
            false,
            "/h",
        );
        assert_eq!(rows[0].go, Go::Dir("/tmp".into()));
        assert!(!rows.iter().any(|r| r.go == Go::Dir("/nope-x".into())));
        let typed = Picker::new(rows.clone(), "/");
        assert_eq!(
            enter(Field::Dir { remote: false }, &typed, "/h").map(|i| i.go),
            Some(Go::Dir("/".into()))
        );
        let p = Picker::new(rows, "tmp");
        assert_eq!(
            enter(Field::Dir { remote: false }, &p, "/h").map(|i| i.go),
            Some(Go::Dir("/tmp".into()))
        );
        assert_eq!(tab(&p).as_deref(), Some("/tmp/"));
        let far = Picker::new(Vec::new(), "/srv/x");
        let remote = enter(Field::Dir { remote: true }, &far, "/h").map(|i| i.go);
        assert_eq!(remote, Some(Go::Dir("/srv/x".into())));
    }
}
