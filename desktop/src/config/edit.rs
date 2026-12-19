//! config.toml edits that keep the user's file: one key changed or removed through toml_edit
//! (comments, order and spacing elsewhere untouched), written through a hidden temp file and a
//! rename so a crash never leaves half a file.

use std::io::Write;
use std::path::Path;

use toml_edit::{DocumentMut, Item, Table};

/// What a key becomes: a string, a TOML value as written (`true`, `0.9`), or removed (back to
/// the default).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Str(String),
    Raw(String),
    Remove,
}

/// `text` with `table.key` (top level when `table` is empty) set to `value`.
pub fn set_in(text: &str, table: &str, key: &str, value: Value) -> std::io::Result<String> {
    let mut doc: DocumentMut = text.parse().map_err(std::io::Error::other)?;
    let root = doc.as_table_mut();
    if value == Value::Remove && !table.is_empty() && !root.contains_key(table) {
        return Ok(text.to_string()); // nothing to remove, and no empty table left behind
    }
    let tab: &mut Table = if table.is_empty() {
        root
    } else {
        let item = root
            .entry(table)
            .or_insert_with(|| Item::Table(Table::new()));
        item.as_table_mut()
            .ok_or_else(|| std::io::Error::other(format!("[{table}] is not a table")))?
    };
    let new: toml_edit::Value = match value {
        Value::Str(s) => s.into(),
        Value::Raw(r) => r.parse().map_err(std::io::Error::other)?,
        Value::Remove => {
            tab.remove(key);
            return Ok(doc.to_string());
        }
    };
    match tab.get_mut(key).and_then(Item::as_value_mut) {
        Some(v) => {
            let decor = v.decor().clone();
            *v = new;
            *v.decor_mut() = decor;
        }
        None => {
            tab.insert(key, toml_edit::value(new));
        }
    }
    Ok(doc.to_string())
}

/// `path` replaced by `text` through `.config.toml.tmp` beside it and a rename.
pub fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(dir)?;
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("config");
    let tmp = dir.join(format!(".{name}.tmp"));
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(text.as_bytes())?;
    f.sync_all()?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "# mine\ntheme = \"auto\" # his note\n\n[glass]\n# blur\nmode = \"off\"\n\n[keys]\n\"alt+v\" = \"none\"\n";

    #[test]
    fn only_the_key_changes() {
        let s = |v: &str| Value::Str(v.into());
        let out = set_in(FILE, "", "theme", s("dark")).unwrap();
        assert_eq!(out, FILE.replace("\"auto\"", "\"dark\""));
        let out = set_in(FILE, "glass", "mode", s("compositor")).unwrap();
        assert_eq!(out, FILE.replace("\"off\"", "\"compositor\""));
        let out = set_in(FILE, "keys", "ctrl+t", s("terminal.new")).unwrap();
        assert!(out.starts_with(FILE));
        assert!(out.ends_with("\"ctrl+t\" = \"terminal.new\"\n"));
        let out = set_in(FILE, "keys", "alt+v", Value::Remove).unwrap();
        assert_eq!(out, FILE.replace("\"alt+v\" = \"none\"\n", ""));
        let out = set_in(FILE, "browser", "zoom", Value::Remove).unwrap();
        assert_eq!(out, FILE, "no empty [browser] added");
        let out = set_in(FILE, "", "theme", Value::Raw("true".into())).unwrap();
        assert_eq!(out, FILE.replace("\"auto\"", "true"));
        let out = set_in(FILE, "glass", "window_opacity", Value::Raw("0.65".into())).unwrap();
        assert!(out.contains("mode = \"off\"\nwindow_opacity = 0.65\n"));
    }

    /// The user's own config.toml, its shape exactly (shared with iter-864, which reads the
    /// top-level `theme`): every write the settings sheet makes keeps it valid TOML, the choice
    /// in that top-level key, and every other line as it was.
    #[test]
    fn the_users_config_stays_whole() {
        const USER: &str = "theme = \"auto\"\n[glass]\nmode = \"compositor\"\n[tmux]\nsession = \"main\"\n[env]\nVALERIE_WHEEL_COALESCE = \"1\"\n[server]\nurl = \"http://192.0.2.4:7878\"\nphone = \"demo-phone\"\n[agent_hub]\n# desk's own hub: its agents are local (12-12). Was http://192.0.2.4:8765\nurl = \"http://127.0.0.1:8765\"\n";
        assert!(USER.parse::<DocumentMut>().is_ok());
        let writes = [
            ("", "theme", Value::Str("dark".into())),
            ("", "reduced_motion", Value::Raw("true".into())),
            ("ui", "scale", Value::Raw("0.85".into())),
            ("glass", "mode", Value::Str("baked".into())),
            ("terminal", "long_command", Value::Raw("110".into())),
            ("keys", "ctrl+t", Value::Str("terminal.new".into())),
            ("", "theme", Value::Remove),
        ];
        for (table, key, v) in writes {
            let out = set_in(USER, table, key, v.clone()).unwrap();
            let doc: DocumentMut = out.parse().expect("still valid TOML");
            let mut kept: Vec<&str> = USER.lines().collect();
            kept.retain(|l| out.lines().any(|o| o == *l));
            let changed = USER.lines().count() - kept.len();
            assert!(
                changed <= 1,
                "{table}.{key}: {changed} lines changed\n{out}"
            );
            if let Value::Str(s) = &v
                && key == "theme"
            {
                assert_eq!(doc["theme"].as_str(), Some(s.as_str()), "top-level theme");
                assert!(doc.get("theme").is_some_and(|t| !t.is_table()));
            }
        }
    }

    #[test]
    fn a_new_table_is_added_at_the_end() {
        let out = set_in(
            "theme = \"dark\"\n",
            "glass",
            "mode",
            Value::Str("baked".into()),
        );
        let out = out.unwrap();
        assert!(out.starts_with("theme = \"dark\"\n"));
        assert!(out.contains("[glass]\nmode = \"baked\"\n"));
        assert!(set_in("glass = 1\n", "glass", "mode", Value::Remove).is_err());
    }

    #[test]
    fn writes_through_a_temp_file() {
        let dir = std::env::temp_dir().join(format!("valerie-config-{}", std::process::id()));
        let path = dir.join("config.toml");
        write_atomic(&path, FILE).unwrap();
        write_atomic(&path, "theme = \"light\"\n").unwrap();
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "theme = \"light\"\n"
        );
        assert!(!dir.join(".config.toml.tmp").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
