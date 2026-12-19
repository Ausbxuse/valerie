//! The user's colours over the built-in palettes, as iter-864's theme files: `themes/dark.toml`
//! and `themes/light.toml` beside config.toml (any token, partial is fine), by token name: `"#rrggbb"`, `"#rgb"`, `"#rrggbb@0.45"` (an
//! alpha) or another token's name (`accent = "blue"`). Never in config.toml, whose top-level
//! `theme = "auto"` a `[theme.*]` table would clash with. Read again on every config change and
//! on each save of a theme file; an unknown token or a bad colour is skipped.

use std::sync::RwLock;

use gpui::Hsla;

use super::{Theme, hex};

/// A kind's (token, value as written) pairs.
type Pairs = Vec<(String, String)>;

/// (dark, light).
static OVERRIDES: RwLock<(Pairs, Pairs)> = RwLock::new((Vec::new(), Vec::new()));

/// A token's colour in `t` by name, for reading and writing.
fn token<'a>(t: &'a mut Theme, name: &str) -> Option<&'a mut Hsla> {
    Some(match name {
        "text" => &mut t.text,
        "text-2" => &mut t.text_2,
        "text-3" => &mut t.text_3,
        "bg" => &mut t.bg,
        "backdrop" => &mut t.backdrop,
        "bg-2" => &mut t.bg_2,
        "line" => &mut t.line,
        "accent" => &mut t.accent,
        "green" => &mut t.green,
        "blue" => &mut t.blue,
        "purple" => &mut t.purple,
        "yellow" => &mut t.yellow,
        "red" => &mut t.red,
        "edge" => &mut t.edge,
        "page" => &mut t.page,
        "bubble" => &mut t.bubble,
        "composer" => &mut t.composer,
        "sel" => &mut t.sel,
        "hover" => &mut t.hover,
        "bar.frame" => &mut t.bar_frame,
        "bar.fg" => &mut t.bar_fg,
        "bar.muted" => &mut t.bar_muted,
        _ => return None,
    })
}

/// `#rrggbb`, `#rgb`, either with `@alpha`; or a token of `t` by name.
fn colour(t: &mut Theme, v: &str) -> Option<Hsla> {
    let v = v.trim();
    let Some(code) = v.strip_prefix('#') else {
        return token(t, v).map(|c| *c);
    };
    let (code, alpha) = match code.split_once('@') {
        Some((c, a)) => (c, a.trim().parse::<f32>().ok()?.clamp(0.0, 1.0)),
        None => (code, 1.0),
    };
    let code = match code.len() {
        3 => code.chars().flat_map(|c| [c, c]).collect(),
        6 => code.to_string(),
        _ => return None,
    };
    Some(hex(u32::from_str_radix(&code, 16).ok()?, alpha))
}

/// `t` with the user's colours for its kind laid over it.
pub fn apply(t: &mut Theme) {
    let Ok(all) = OVERRIDES.read() else { return };
    let list = if t.dark { &all.0 } else { &all.1 };
    for (name, v) in list {
        if let Some(c) = colour(t, v)
            && let Some(slot) = token(t, name)
        {
            *slot = c;
        }
    }
}

/// How many colours the theme files set.
pub fn count() -> usize {
    OVERRIDES.read().map_or(0, |o| o.0.len() + o.1.len())
}

/// The (token, value) pairs of a TOML table's strings, nested tables as `table.key`.
fn pairs(table: &toml_edit::Table, prefix: &str, out: &mut Vec<(String, String)>) {
    for (k, item) in table.iter() {
        if let Some(sub) = item.as_table() {
            pairs(sub, &format!("{prefix}{k}."), out);
        } else if let Some(v) = item.as_str() {
            out.push((format!("{prefix}{k}"), v.to_string()));
        }
    }
}

/// A theme file's (token, value) pairs; a file that doesn't parse gives none.
fn read(file: Option<&str>) -> Vec<(String, String)> {
    let mut out = Vec::new();
    if let Some(doc) = file.and_then(|f| f.parse::<toml_edit::DocumentMut>().ok()) {
        pairs(doc.as_table(), "", &mut out);
    }
    out
}

/// The theme files beside config.toml.
pub fn file(kind: &str) -> Option<std::path::PathBuf> {
    Some(
        crate::config::path()?
            .with_file_name("themes")
            .join(format!("{kind}.toml")),
    )
}

/// Reads the theme files again.
pub fn reload() {
    let text = |k: &str| file(k).and_then(|p| std::fs::read_to_string(p).ok());
    let (dark, light) = (
        read(text("dark").as_deref()),
        read(text("light").as_deref()),
    );
    if let Ok(mut o) = OVERRIDES.write() {
        *o = (dark, light);
    }
}

#[cfg(test)]
#[path = "overrides_tests.rs"]
mod tests;
