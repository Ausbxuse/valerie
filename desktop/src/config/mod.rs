//! The one place `~/.config/valerie/config.toml` is read and written: its path (VALERIE_CONFIG,
//! else XDG), the text of this run (read once, replaced on every write), and `set`, which
//! edits only the changed key (comments and order kept) and writes atomically; the `Config`
//! global's generation moves on each write, and on each change made outside the app (`watch`), so
//! windows observe it and apply it live.

mod edit;
mod watch;

use std::path::PathBuf;
use std::sync::{Arc, RwLock};

use gpui::{App, Global};

pub use edit::write_atomic;
pub use edit::{Value, set_in};
pub use watch::follow;

/// Set again on every write; windows `observe_global::<Config>` to apply settings live.
pub struct Config;

impl Global for Config {}

/// `VALERIE_CONFIG`, else `$XDG_CONFIG_HOME/valerie/config.toml` (`~/.config` by default).
pub fn path() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("VALERIE_CONFIG") {
        return Some(p.into());
    }
    Some(xdg()?.join("valerie/config.toml"))
}

/// The user's config folder: `$XDG_CONFIG_HOME`, else `~/.config`.
pub fn xdg() -> Option<PathBuf> {
    let env = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    env.filter(|p| p.is_absolute())
        .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".config")))
}

static TEXT: RwLock<Option<(u64, Arc<str>)>> = RwLock::new(None);

/// The file's text and its generation (0 = as read at start); empty when there is no file.
pub fn text() -> (u64, Arc<str>) {
    if let Some(t) = TEXT.read().ok().and_then(|t| t.clone()) {
        return t;
    }
    let read = path().and_then(|p| std::fs::read_to_string(p).ok());
    let t = (0, Arc::<str>::from(read.unwrap_or_default()));
    if let Ok(mut slot) = TEXT.write() {
        return slot.get_or_insert(t).clone();
    }
    t
}

/// Writes `value` at `table.key` (top level when `table` is empty) into the file and makes it
/// this run's config; the windows then apply it.
pub fn set(table: &str, key: &str, value: Value, cx: &mut App) -> std::io::Result<()> {
    let path = path().ok_or_else(|| std::io::Error::other("no config path"))?;
    let on_disk = std::fs::read_to_string(&path).unwrap_or_default();
    let new = set_in(&on_disk, table, key, value)?;
    edit::write_atomic(&path, &new)?;
    adopt(new, cx);
    Ok(())
}

/// Makes `new` this run's config and has the windows apply it; the same text is no change.
fn adopt(new: String, cx: &mut App) {
    let (generation, now) = text();
    if *now == *new {
        return;
    }
    if let Ok(mut slot) = TEXT.write() {
        *slot = Some((generation + 1, Arc::from(new)));
    }
    crate::theme::size::rescale();
    crate::motion::reread();
    crate::theme::overrides::reload();
    cx.set_global(Config);
    cx.refresh_windows();
}

/// The file's top-level `theme` (auto | dark | light), as iter-864's schema reads it.
pub fn theme() -> Option<String> {
    raw("", "theme")
}

/// The number at `table.key` (a TOML number, or one in quotes); `None` when unset or unreadable.
pub fn number(table: &str, key: &str) -> Option<f32> {
    number_in(&text().1, table, key)
}

/// The value at `table.key` (top level when `table` is empty) as written, a string's quotes
/// dropped; `None` when unset or the file doesn't parse.
pub fn raw(table: &str, key: &str) -> Option<String> {
    raw_in(&text().1, table, key)
}

fn raw_in(text: &str, table: &str, key: &str) -> Option<String> {
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let item = match table {
        "" => doc.get(key)?,
        t => doc.get(t)?.get(key)?,
    };
    let v = item.as_value()?;
    let text = v.as_str().map(str::to_string);
    let flag = || v.as_bool().map(|b| b.to_string());
    let int = || v.as_integer().map(|i| i.to_string());
    text.or_else(flag)
        .or_else(int)
        .or_else(|| v.as_float().map(|f| f.to_string()))
}

fn number_in(text: &str, table: &str, key: &str) -> Option<f32> {
    let doc: toml_edit::DocumentMut = text.parse().ok()?;
    let item = doc.get(table)?.get(key)?;
    let int = || item.as_integer().map(|i| i as f32);
    let quoted = || item.as_str()?.trim().parse().ok();
    item.as_float()
        .map(|f| f as f32)
        .or_else(int)
        .or_else(quoted)
}

#[cfg(test)]
mod tests {
    #[test]
    fn numbers_in_any_spelling() {
        let file = "[ui]\nscale = 1.0 # big\n[browser]\nzoom = \"0.9\"\n[x]\nn = 2\nbad = \"z\"\n";
        let n = |t: &str, k: &str| super::number_in(file, t, k);
        assert_eq!(n("ui", "scale"), Some(1.0));
        assert_eq!(n("browser", "zoom"), Some(0.9));
        assert_eq!(n("x", "n"), Some(2.0));
        assert_eq!(n("x", "bad"), None);
        assert_eq!(n("ui", "zoom"), None);
        assert_eq!(super::number_in("not = = toml", "ui", "scale"), None);
    }

    #[test]
    fn raw_values_as_written() {
        let file = "theme = \"dark\" # x\nreduced_motion = true\n[ui]\nscale = 1.25\n";
        let r = |t: &str, k: &str| super::raw_in(file, t, k);
        assert_eq!(r("", "theme").as_deref(), Some("dark"));
        assert_eq!(r("", "reduced_motion").as_deref(), Some("true"));
        assert_eq!(r("ui", "scale").as_deref(), Some("1.25"));
        assert_eq!(r("ui", "zoom"), None);
    }
}
