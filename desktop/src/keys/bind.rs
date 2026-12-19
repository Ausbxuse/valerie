//! The live keymap: the table's default chords with `[keys]` from config.toml on top
//! (`"ctrl+t" = "terminal.new"` adds a chord, `"alt+v" = "none"` frees one), as of the last write; and how
//! a chord is spelt (`alt+shift+h` in the file, `Alt-Shift-h` on screen).

use std::sync::{Arc, RwLock};

use super::table::{self, BINDINGS};
use crate::shell::keymap::{Action, Chord};

/// A chord, normalised: the key lower case as gpui names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bound {
    pub key: String,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
}

/// Every bound chord and its action, in the table's order.
pub struct Keymap {
    pub chords: Vec<(Bound, Action)>,
}

/// The keymap of this run: the defaults and the user's `[keys]`, rebuilt after a settings write.
pub fn current() -> Arc<Keymap> {
    static AT: RwLock<Option<(u64, Arc<Keymap>)>> = RwLock::new(None);
    let (generation, text) = crate::config::text();
    if let Some((g, map)) = AT.read().ok().and_then(|a| a.clone())
        && g == generation
    {
        return map;
    }
    let map = Arc::new(Keymap::new(&text));
    if let Ok(mut slot) = AT.write() {
        *slot = Some((generation, map.clone()));
    }
    map
}

impl Keymap {
    /// The defaults with the `[keys]` table of `toml` applied; a line naming an unknown action or
    /// an unreadable chord is skipped.
    pub fn new(toml: &str) -> Keymap {
        let mut chords: Vec<(Bound, Action)> = BINDINGS
            .iter()
            .flat_map(|b| {
                b.chords
                    .iter()
                    .filter_map(|c| parse(c))
                    .map(|c| (c, b.action))
            })
            .collect();
        for (lhs, rhs) in keys_table(toml) {
            let Some(chord) = parse(&lhs) else { continue };
            let unbind = matches!(rhs.as_str(), "none" | "unbind" | "");
            let action = table::named(&rhs);
            if !unbind && action.is_none() {
                continue;
            }
            chords.retain(|(c, _)| *c != chord);
            if let Some(a) = action {
                chords.push((chord, a));
            }
        }
        Keymap { chords }
    }

    /// The action `chord` runs; `None` leaves the key to the focused column.
    pub fn action(&self, chord: Chord) -> Option<Action> {
        let key = chord.key.to_ascii_lowercase();
        let hit = |b: &Bound| {
            b.key == key
                && (b.ctrl, b.alt, b.shift, b.platform)
                    == (chord.ctrl, chord.alt, chord.shift, chord.platform)
        };
        self.chords.iter().find(|(b, _)| hit(b)).map(|(_, a)| *a)
    }

    /// The chords bound to `action`, as the bars write them.
    pub fn labels(&self, action: Action) -> Vec<String> {
        let mine = self.chords.iter().filter(|(_, a)| *a == action);
        mine.map(|(b, _)| label(b)).collect()
    }
}

/// `"chord" = "action"` lines of the file's `[keys]` table, comments stripped.
pub fn keys_table(toml: &str) -> Vec<(String, String)> {
    let mut inside = false;
    let mut out = Vec::new();
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line.split('#').next().unwrap_or("").trim() == "[keys]";
            continue;
        }
        if !inside || line.starts_with('#') {
            continue;
        }
        let unq = |s: &str| s.trim().trim_matches('"').to_string();
        let Some((lhs, rest)) = line.strip_prefix('"').and_then(|l| l.split_once('"')) else {
            continue;
        };
        let Some(rhs) = rest.trim().strip_prefix('=') else {
            continue;
        };
        let rhs = rhs.trim();
        let rhs = match rhs.strip_prefix('"').and_then(|r| r.split_once('"')) {
            Some((v, _)) => v.to_string(),
            None => unq(rhs.split('#').next().unwrap_or("")),
        };
        out.push((lhs.to_string(), rhs));
    }
    out
}

/// `alt+d`, `Alt-Shift-q`, `alt+Q` (= alt+shift+q), `ctrl+space`, `f1`.
pub fn parse(s: &str) -> Option<Bound> {
    let s = s.trim();
    let (mods, key) = match s.rfind(['+', '-']) {
        Some(i) if i + 1 < s.len() => (&s[..i], &s[i + 1..]),
        Some(i) if i > 0 => (&s[..i - 1], &s[i..]),
        _ => ("", s),
    };
    let mut b = Bound {
        key: key_name(key)?,
        ctrl: false,
        alt: false,
        shift: key.len() == 1 && key.chars().all(|c| c.is_ascii_uppercase()),
        platform: false,
    };
    for m in mods.split(['+', '-']).filter(|m| !m.is_empty()) {
        match m.to_ascii_lowercase().as_str() {
            "alt" | "meta" | "m" => b.alt = true,
            "ctrl" | "control" | "c" => b.ctrl = true,
            "shift" | "s" => b.shift = true,
            "super" | "cmd" | "platform" | "win" => b.platform = true,
            _ => return None,
        }
    }
    Some(b)
}

/// gpui's name for a key the file may spell another way.
fn key_name(k: &str) -> Option<String> {
    let low = k.to_ascii_lowercase();
    let named = match low.as_str() {
        "spc" => "space",
        "return" | "cr" => "enter",
        "esc" => "escape",
        "comma" => ",",
        "period" | "dot" => ".",
        "semicolon" => ";",
        "minus" => "-",
        "equal" | "equals" => "=",
        "slash" => "/",
        "backtick" | "grave" => "`",
        "backslash" => "\\",
        s => s,
    };
    let fkey = named.len() >= 2 && named.starts_with('f') && named[1..].parse::<u8>().is_ok();
    let word = ["space", "enter", "escape", "tab", "backspace", "delete"].contains(&named);
    let one = named.chars().count() == 1 && named.chars().all(|c| c.is_ascii_graphic());
    (fkey || word || one).then(|| named.to_string())
}

/// A chord as the bars write it: `Ctrl-Shift-p`, `Alt-Enter`, `F1`.
pub fn label(b: &Bound) -> String {
    let mut s = String::new();
    for (on, w) in [
        (b.ctrl, "Ctrl-"),
        (b.alt, "Alt-"),
        (b.shift, "Shift-"),
        (b.platform, "Super-"),
    ] {
        if on {
            s.push_str(w);
        }
    }
    let mut key = b.key.chars();
    match (key.next(), b.key.len()) {
        (Some(first), n) if n > 1 => s.extend(first.to_uppercase().chain(key)),
        _ => s.push_str(&b.key),
    }
    s
}

#[cfg(test)]
#[path = "bind_tests.rs"]
mod tests;
